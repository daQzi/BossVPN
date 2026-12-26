use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use bossvpn_core::{AppConfig, HttpRouteTarget, RouteMode};
use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue, CONNECTION, HOST, UPGRADE};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, Uri, Version};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as AutoServerBuilder;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use crate::tls::LocalCaManager;

type ProxyBody = BoxBody<Bytes, hyper::Error>;
type HttpClient = Client<HttpsConnector<HttpConnector>, Incoming>;

#[derive(Debug, Clone)]
struct CompiledTarget {
    upstream_origin: String, // e.g. "http://10.10.1.10:8900"
    path_prefix: String,     // "" or "/gitlab"
    override_host: Option<String>,
    strip_response_headers: HashSet<String>,
}

#[derive(Debug, Default)]
struct CompiledHttpRoutes {
    local: HashMap<String, CompiledTarget>,
    vpn: HashMap<String, CompiledTarget>,
}

fn compile_target(config: &AppConfig, target: &HttpRouteTarget) -> Result<CompiledTarget> {
    let origin = config.resolved_http_upstream(&target.upstream)?;
    Ok(CompiledTarget {
        upstream_origin: origin.trim_end_matches('/').to_string(),
        path_prefix: target.path_prefix.clone(),
        override_host: target.override_host.clone(),
        strip_response_headers: target
            .strip_response_headers
            .iter()
            .map(|h| h.to_ascii_lowercase())
            .collect(),
    })
}

fn compile_routes(config: &AppConfig) -> Result<(CompiledHttpRoutes, HashSet<String>)> {
    let mut routes = CompiledHttpRoutes::default();
    let mut tls_domains = HashSet::new();

    for svc in &config.services {
        if !svc.enabled {
            continue;
        }
        let local_target = compile_target(config, &svc.local)?;
        let vpn_target = compile_target(config, &svc.vpn)?;
        for domain in &svc.domains {
            let d = domain.to_ascii_lowercase();
            routes.local.insert(d.clone(), local_target.clone());
            routes.vpn.insert(d, vpn_target.clone());
        }
        for td in &svc.tls_domains {
            tls_domains.insert(td.to_ascii_lowercase());
        }
    }
    Ok((routes, tls_domains))
}

pub struct ProxyEngine {
    routes: Arc<ArcSwap<CompiledHttpRoutes>>,
    mode: Arc<ArcSwap<RouteMode>>,
    client: HttpClient,
    ca: Option<Arc<LocalCaManager>>,
    http_listening: Arc<AtomicBool>,
    https_listening: Arc<AtomicBool>,
}

impl ProxyEngine {
    pub fn new(ca: Option<Arc<LocalCaManager>>) -> Result<Self> {
        let mut http_conn = HttpConnector::new();
        http_conn.enforce_http(false);
        http_conn.set_nodelay(true);

        // Explicitly bypass HTTP_PROXY / HTTPS_PROXY / ALL_PROXY env vars.
        let https_conn = HttpsConnectorBuilder::new()
            .with_native_roots()
            .context("load system native TLS roots")?
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .wrap_connector(http_conn);

        let client = Client::builder(TokioExecutor::new()).build(https_conn);

        Ok(Self {
            routes: Arc::new(ArcSwap::from_pointee(CompiledHttpRoutes::default())),
            mode: Arc::new(ArcSwap::from_pointee(RouteMode::Local)),
            client,
            ca,
            http_listening: Arc::new(AtomicBool::new(false)),
            https_listening: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn reload(&self, config: &AppConfig) -> Result<()> {
        let (compiled, tls_domains) = compile_routes(config)?;
        self.routes.store(Arc::new(compiled));
        if let Some(ref ca) = self.ca {
            ca.update_allowed_domains(tls_domains);
        }
        Ok(())
    }

    pub fn set_mode(&self, mode: RouteMode) {
        self.mode.store(Arc::new(mode));
    }

    #[allow(dead_code)]
    pub fn mode(&self) -> RouteMode {
        **self.mode.load()
    }

    pub fn http_listening(&self) -> bool {
        self.http_listening.load(Ordering::Relaxed)
    }

    pub fn https_listening(&self) -> bool {
        self.https_listening.load(Ordering::Relaxed)
    }

    pub async fn start_http(
        self: &Arc<Self>,
        addr: SocketAddr,
        cancel: CancellationToken,
    ) -> Result<SocketAddr> {
        let listener = TcpListener::bind(addr)
            .await
            .with_context(|| format!("bind HTTP proxy on {addr}"))?;
        let local_addr = listener.local_addr()?;
        self.http_listening.store(true, Ordering::Relaxed);

        let engine = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        engine.http_listening.store(false, Ordering::Relaxed);
                        break;
                    }
                    accepted = listener.accept() => {
                        let Ok((stream, remote_addr)) = accepted else {
                            continue;
                        };
                        let _ = stream.set_nodelay(true);
                        let eng = Arc::clone(&engine);
                        tokio::spawn(async move {
                            let io = TokioIo::new(stream);
                            let svc = service_fn(move |req| {
                                let e = Arc::clone(&eng);
                                async move { Ok::<_, hyper::Error>(e.handle_request(req, remote_addr, "http").await) }
                            });
                            let _ = AutoServerBuilder::new(TokioExecutor::new())
                                .serve_connection_with_upgrades(io, svc)
                                .await;
                        });
                    }
                }
            }
        });

        Ok(local_addr)
    }

    pub async fn start_https(
        self: &Arc<Self>,
        addr: SocketAddr,
        cancel: CancellationToken,
    ) -> Result<SocketAddr> {
        let ca = self
            .ca
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Local CA not initialized for HTTPS proxy"))?;
        let tls_cfg = ca.build_server_config();
        let acceptor = TlsAcceptor::from(tls_cfg);

        let listener = TcpListener::bind(addr)
            .await
            .with_context(|| format!("bind HTTPS proxy on {addr}"))?;
        let local_addr = listener.local_addr()?;
        self.https_listening.store(true, Ordering::Relaxed);

        let engine = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        engine.https_listening.store(false, Ordering::Relaxed);
                        break;
                    }
                    accepted = listener.accept() => {
                        let Ok((stream, remote_addr)) = accepted else {
                            continue;
                        };
                        let _ = stream.set_nodelay(true);
                        let acc = acceptor.clone();
                        let eng = Arc::clone(&engine);
                        tokio::spawn(async move {
                            let Ok(tls_stream) = acc.accept(stream).await else {
                                return;
                            };
                            let io = TokioIo::new(tls_stream);
                            let svc = service_fn(move |req| {
                                let e = Arc::clone(&eng);
                                async move { Ok::<_, hyper::Error>(e.handle_request(req, remote_addr, "https").await) }
                            });
                            let _ = AutoServerBuilder::new(TokioExecutor::new())
                                .serve_connection_with_upgrades(io, svc)
                                .await;
                        });
                    }
                }
            }
        });

        Ok(local_addr)
    }

    async fn handle_request(
        &self,
        mut req: Request<Incoming>,
        remote_addr: SocketAddr,
        scheme: &str,
    ) -> Response<ProxyBody> {
        let original_host = extract_request_host(&req);
        let Some(ref raw_host) = original_host else {
            return text_response(StatusCode::BAD_REQUEST, "Missing Host header");
        };
        let lookup_host = strip_port(raw_host).to_ascii_lowercase();

        let routes = self.routes.load();
        let mode = **self.mode.load();
        let table = match mode {
            RouteMode::Local => &routes.local,
            RouteMode::Vpn => &routes.vpn,
        };
        let Some(target) = table.get(&lookup_host).cloned() else {
            return text_response(StatusCode::NOT_FOUND, "Unknown company service");
        };

        let path_and_query = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/");
        let upstream_uri_str = format!(
            "{}{}{}",
            target.upstream_origin, target.path_prefix, path_and_query
        );
        let upstream_uri: Uri = match upstream_uri_str.parse() {
            Ok(u) => u,
            Err(e) => {
                tracing::error!("invalid upstream URI '{upstream_uri_str}': {e}");
                return text_response(StatusCode::BAD_GATEWAY, "Invalid upstream URI");
            }
        };

        let is_upgrade = is_upgrade_request(&req);
        let client_upgrade = if is_upgrade {
            Some(hyper::upgrade::on(&mut req))
        } else {
            None
        };

        *req.uri_mut() = upstream_uri;
        // Incoming HTTPS clients often negotiate HTTP/2 via ALPN; normalize to HTTP/1.1
        // so hyper does not reject HTTP/2 over plain `http://` upstreams (UserUnsupportedVersion).
        *req.version_mut() = Version::HTTP_11;
        let headers = req.headers_mut();
        strip_hop_by_hop_headers(headers, is_upgrade);

        // Set upstream Host header
        let host_value = target
            .override_host
            .as_deref()
            .unwrap_or(raw_host.as_str());
        if let Ok(hv) = HeaderValue::from_str(host_value) {
            headers.insert(HOST, hv);
        }

        // Standard forwarding headers
        if let Ok(hv) = HeaderValue::from_str(scheme) {
            headers.insert(HeaderName::from_static("x-forwarded-proto"), hv);
        }
        if let Ok(hv) = HeaderValue::from_str(raw_host) {
            headers.insert(HeaderName::from_static("x-forwarded-host"), hv);
        }
        let client_ip = remote_addr.ip().to_string();
        let xff_val = match headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            Some(prev) => format!("{prev}, {client_ip}"),
            None => client_ip,
        };
        if let Ok(hv) = HeaderValue::from_str(&xff_val) {
            headers.insert(HeaderName::from_static("x-forwarded-for"), hv);
        }

        match self.client.request(req).await {
            Ok(mut resp) => {
                let status = resp.status();
                let resp_headers = resp.headers_mut();
                strip_hop_by_hop_headers(resp_headers, status == StatusCode::SWITCHING_PROTOCOLS);
                for h in &target.strip_response_headers {
                    if let Ok(name) = HeaderName::from_bytes(h.as_bytes()) {
                        resp_headers.remove(&name);
                    }
                }

                if status == StatusCode::SWITCHING_PROTOCOLS {
                    if let Some(c_up) = client_upgrade {
                        let s_up = hyper::upgrade::on(&mut resp);
                        tokio::spawn(async move {
                            if let Ok((upgraded_client, upgraded_server)) =
                                tokio::try_join!(c_up, s_up)
                            {
                                let mut c_io = TokioIo::new(upgraded_client);
                                let mut s_io = TokioIo::new(upgraded_server);
                                let _ = tokio::io::copy_bidirectional(&mut c_io, &mut s_io).await;
                            }
                        });
                    }
                }

                resp.map(|b| b.boxed())
            }
            Err(e) => {
                tracing::warn!("upstream error for {lookup_host} -> {upstream_uri_str}: {e}");
                text_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("BossVPN upstream error: {e}"),
                )
            }
        }
    }
}

fn extract_request_host(req: &Request<Incoming>) -> Option<String> {
    if let Some(host) = req.headers().get(HOST).and_then(|v| v.to_str().ok()) {
        if !host.is_empty() {
            return Some(host.to_string());
        }
    }
    req.uri().authority().map(|a| a.to_string())
}

fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        host.rsplit_once(']').map(|(h, _)| h).unwrap_or(host)
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    }
}

fn is_upgrade_request(req: &Request<Incoming>) -> bool {
    req.headers().contains_key(UPGRADE)
        && req
            .headers()
            .get(CONNECTION)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_ascii_lowercase().contains("upgrade"))
            .unwrap_or(false)
}

fn strip_hop_by_hop_headers(headers: &mut hyper::HeaderMap, keep_upgrade: bool) {
    let custom_connection: Vec<String> = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    for name in custom_connection {
        if keep_upgrade && name == "upgrade" {
            continue;
        }
        if let Ok(hn) = HeaderName::from_bytes(name.as_bytes()) {
            headers.remove(&hn);
        }
    }

    for static_name in [
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailers",
        "transfer-encoding",
    ] {
        headers.remove(static_name);
    }

    if !keep_upgrade {
        headers.remove(CONNECTION);
        headers.remove(UPGRADE);
    }
}

fn text_response(status: StatusCode, message: &str) -> Response<ProxyBody> {
    let body = Full::new(Bytes::from(message.to_string()))
        .map_err(|never| match never {})
        .boxed();
    Response::builder()
        .status(status)
        .header("content-type", "text/plain; charset=utf-8")
        .body(body)
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bossvpn_core::{HttpRouteTarget, ProxyConfig, ServiceRule, VpnConfig};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_echo_server(label: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let host_line = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("host:"))
                        .unwrap_or("");
                    let body = format!("{label}|{first_line}|{host_line}");
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nStrict-Transport-Security: max-age=31536000\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });
        addr
    }

    async fn send_raw_http(addr: SocketAddr, host: &str, path: &str) -> String {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn proxy_routes_rewrites_strips_hsts_and_flips_mode() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let local_addr = spawn_echo_server("LOCAL").await;
        let vpn_addr = spawn_echo_server("VPN").await;

        let ca_dir = tempfile::tempdir().unwrap();
        let ca = LocalCaManager::load_or_create(ca_dir.path()).unwrap();
        let engine = Arc::new(ProxyEngine::new(Some(Arc::clone(&ca))).unwrap());

        let cfg = AppConfig {
            schema_version: 2,
            proxy: ProxyConfig::default(),
            endpoints: vec![],
            vpn: VpnConfig {
                active_profile_id: "p1".into(),
                connect_timeout_seconds: 30,
                disconnect_timeout_seconds: 15,
                profiles: vec![],
            },
            services: vec![ServiceRule {
                id: "gitlab".into(),
                name: "GitLab".into(),
                enabled: true,
                domains: vec!["gitlab.example.internal".into(), "git.example.internal".into()],
                tls_domains: vec!["git.example.internal".into()],
                open_url: None,
                local: HttpRouteTarget {
                    upstream: format!("http://{local_addr}"),
                    path_prefix: String::new(),
                    override_host: Some("gitlab.example.internal".into()),
                    strip_response_headers: vec!["Strict-Transport-Security".into()],
                },
                vpn: HttpRouteTarget {
                    upstream: format!("http://{vpn_addr}"),
                    path_prefix: "/gitlab".into(),
                    override_host: None,
                    strip_response_headers: vec!["Strict-Transport-Security".into()],
                },
            }],
            host_aliases: vec![],
            quick_links: vec![],
        };
        engine.reload(&cfg).unwrap();

        let cancel = CancellationToken::new();
        let proxy_http = engine
            .start_http("127.0.0.1:0".parse().unwrap(), cancel.clone())
            .await
            .unwrap();
        let proxy_https = engine
            .start_https("127.0.0.1:0".parse().unwrap(), cancel.clone())
            .await
            .unwrap();

        // Local mode HTTP
        let r1 = send_raw_http(proxy_http, "git.example.internal", "/group/repo?ref=main").await;
        assert!(r1.contains("LOCAL|GET /group/repo?ref=main HTTP/1.1|host: gitlab.example.internal"), "got: {r1}");
        assert!(!r1.to_ascii_lowercase().contains("strict-transport-security"));

        // Unknown host -> 404
        let r404 = send_raw_http(proxy_http, "unknown.local", "/").await;
        assert!(r404.contains("404 Not Found"));

        // Flip to VPN mode
        engine.set_mode(RouteMode::Vpn);
        let r2 = send_raw_http(proxy_http, "git.example.internal", "/group/repo?ref=main").await;
        assert!(r2.contains("VPN|GET /gitlab/group/repo?ref=main HTTP/1.1|host: git.example.internal"), "got: {r2}");

        // HTTPS with allowed SNI trusting our local CA
        let mut root_store = rustls::RootCertStore::empty();
        let mut reader = std::io::BufReader::new(ca.cert_pem().as_bytes());
        for cert in rustls::pki_types::pem::PemObject::pem_reader_iter(&mut reader) {
            let cert = cert.unwrap();
            root_store.add(cert).unwrap();
        }
        let client_tls = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(root_store.clone())
                .with_no_client_auth(),
        );
        let connector = tokio_rustls::TlsConnector::from(client_tls);
        let tcp = tokio::net::TcpStream::connect(proxy_https).await.unwrap();
        let server_name = rustls::pki_types::ServerName::try_from("git.example.internal").unwrap();
        let mut tls_stream = connector.connect(server_name, tcp).await.unwrap();
        tls_stream
            .write_all(b"GET /hello HTTP/1.1\r\nHost: git.example.internal\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut https_out = String::new();
        tls_stream.read_to_string(&mut https_out).await.unwrap();
        assert!(https_out.contains("VPN|GET /gitlab/hello HTTP/1.1"), "got: {https_out}");
        assert!(!https_out.to_ascii_lowercase().contains("strict-transport-security"));

        // HTTP/2 over TLS (ALPN h2) forwarded to plain HTTP/1.1 upstream must not return 502 UserUnsupportedVersion
        let mut h2_client_cfg = rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();
        h2_client_cfg.alpn_protocols = vec![b"h2".to_vec()];
        let h2_connector = tokio_rustls::TlsConnector::from(Arc::new(h2_client_cfg));
        let tcp_h2 = tokio::net::TcpStream::connect(proxy_https).await.unwrap();
        let h2_name = rustls::pki_types::ServerName::try_from("git.example.internal").unwrap();
        let h2_tls = h2_connector.connect(h2_name, tcp_h2).await.unwrap();
        let (mut sender, conn) =
            hyper::client::conn::http2::handshake(TokioExecutor::new(), TokioIo::new(h2_tls))
                .await
                .unwrap();
        tokio::spawn(async move {
            let _ = conn.await;
        });
        let h2_req = Request::builder()
            .version(Version::HTTP_2)
            .uri("https://git.example.internal/h2-check")
            .body(http_body_util::Empty::<Bytes>::new())
            .unwrap();
        let h2_resp = sender.send_request(h2_req).await.unwrap();
        assert_eq!(h2_resp.status(), StatusCode::OK);
        let h2_body = h2_resp.into_body().collect().await.unwrap().to_bytes();
        let h2_text = String::from_utf8_lossy(&h2_body);
        assert!(h2_text.contains("VPN|GET /gitlab/h2-check HTTP/1.1"), "got: {h2_text}");

        // Unauthorized SNI must fail handshake
        let tcp2 = tokio::net::TcpStream::connect(proxy_https).await.unwrap();
        let bad_name = rustls::pki_types::ServerName::try_from("unauthorized.example.com").unwrap();
        let connector2 = tokio_rustls::TlsConnector::from(Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(rustls::RootCertStore::empty())
                .with_no_client_auth(),
        ));
        assert!(connector2.connect(bad_name, tcp2).await.is_err());

        cancel.cancel();
    }
}
