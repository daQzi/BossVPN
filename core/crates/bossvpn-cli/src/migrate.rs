use std::collections::{BTreeMap, HashSet};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use anyhow::{Context, Result};
use bossvpn_core::{
    config::{default_user_config_dir, normalize_domain, normalize_path_prefix, save_config_atomic},
    AppConfig, EndpointVar, HttpRouteTarget, ProxyConfig, QuickLink, QuickLinkVisibility,
    ServiceRule, VpnConfig, VpnKind, VpnProfile, DEFAULT_KEYCHAIN_SERVICE, DEFAULT_OPENVPN_BIN,
};
use regex::Regex;
use serde::Deserialize;
use url::Url;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConfig {
    #[serde(default)]
    vpn: Option<LegacyVpn>,
    #[serde(default)]
    services: Vec<LegacyService>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyVpn {
    #[serde(default)]
    profile_name: Option<String>,
    #[serde(default)]
    connect_timeout_seconds: Option<u64>,
    #[serde(default)]
    disconnect_timeout_seconds: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyService {
    id: String,
    name: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    aliases: Vec<String>,
    routes: LegacyRoutes,
}

#[derive(Debug, Deserialize)]
struct LegacyRoutes {
    local: LegacyRouteTarget,
    vpn: LegacyRouteTarget,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyRouteTarget {
    upstream: String,
    #[serde(default)]
    strip_prefix: bool,
    #[serde(default)]
    path_prefix: Option<String>,
    #[serde(default)]
    host_header: Option<String>,
}

struct CaddyTlsInfo {
    tls_domains: HashSet<String>,
    strip_hsts_domains: HashSet<String>,
}

fn parse_caddy_tls_info(local_caddy: &str, vpn_caddy: &str) -> CaddyTlsInfo {
    let https_re = Regex::new(r"(?m)^\s*https://([A-Za-z0-9.-]+)(?::\d+)?\s*\{").unwrap();
    let mut tls_domains = HashSet::new();
    let mut strip_hsts_domains = HashSet::new();

    for text in [local_caddy, vpn_caddy] {
        let mut current_domains: Vec<String> = Vec::new();
        let mut depth = 0i32;
        for line in text.lines() {
            if depth == 0 {
                if let Some(cap) = https_re.captures(line) {
                    let dom = normalize_domain(&cap[1]);
                    tls_domains.insert(dom.clone());
                    current_domains = vec![dom];
                }
            } else if !current_domains.is_empty()
                && line.to_ascii_lowercase().contains("header_down")
                && line.to_ascii_lowercase().contains("-strict-transport-security")
            {
                for d in &current_domains {
                    strip_hsts_domains.insert(d.clone());
                }
            }
            let opens = line.chars().filter(|c| *c == '{').count() as i32;
            let closes = line.chars().filter(|c| *c == '}').count() as i32;
            depth = (depth + opens - closes).max(0);
            if depth == 0 {
                current_domains.clear();
            }
        }
    }

    CaddyTlsInfo {
        tls_domains,
        strip_hsts_domains,
    }
}

fn find_default_ovpn() -> Option<PathBuf> {
    let dir = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents/vpn资料"))?;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("ovpn") {
            return Some(path);
        }
    }
    None
}

fn extract_username(profile_name: Option<&str>) -> String {
    if let Some(pn) = profile_name {
        if let Some(start) = pn.find('[') {
            if let Some(end) = pn[start + 1..].find(']') {
                let u = pn[start + 1..start + 1 + end].trim();
                if !u.is_empty() {
                    return u.to_string();
                }
            }
        }
        if let Some(rest) = pn.strip_prefix("company-") {
            if !rest.trim().is_empty() {
                return rest.trim().to_string();
            }
        }
    }
    std::env::var("USER").unwrap_or_default()
}

fn endpoint_id_for_host(host: &str, service_id: &str, side: &str) -> (String, String, String) {
    let _ = host;
    (
        format!("{side}-{service_id}"),
        format!("{service_id} ({side})"),
        "从旧配置自动迁移".into(),
    )
}

fn templatize_upstream(
    raw_upstream: &str,
    service_id: &str,
    side: &str,
    endpoints: &mut BTreeMap<String, EndpointVar>,
    host_to_ep: &mut BTreeMap<String, String>,
) -> Result<String> {
    let parsed = Url::parse(raw_upstream)
        .with_context(|| format!("invalid legacy upstream URL: {raw_upstream}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("missing host in {raw_upstream}"))?
        .to_ascii_lowercase();
    let scheme = parsed.scheme();
    let port = parsed
        .port()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });

    let ep_id = if let Some(existing) = host_to_ep.get(&host) {
        existing.clone()
    } else {
        let (id, name, note) = endpoint_id_for_host(&host, service_id, side);
        host_to_ep.insert(host.clone(), id.clone());
        endpoints.entry(id.clone()).or_insert(EndpointVar {
            id: id.clone(),
            name,
            host: host.clone(),
            note,
        });
        id
    };
    Ok(format!("{scheme}://${{{ep_id}}}:{port}"))
}

pub fn migrate_legacy(
    legacy_dir: Option<PathBuf>,
    ovpn_override: Option<PathBuf>,
    output_path: Option<PathBuf>,
) -> Result<(PathBuf, Option<PathBuf>)> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("HOME environment variable not set"))?;
    let legacy_dir = legacy_dir.unwrap_or_else(|| home.join(".config").join("company-network"));
    let legacy_cfg_path = legacy_dir.join("config.json");
    let raw = fs::read_to_string(&legacy_cfg_path)
        .with_context(|| format!("read legacy config {}", legacy_cfg_path.display()))?;
    let legacy: LegacyConfig =
        serde_json::from_str(&raw).context("parse legacy config.json")?;

    let local_caddy = fs::read_to_string(legacy_dir.join("Caddyfile.local")).unwrap_or_default();
    let vpn_caddy = fs::read_to_string(legacy_dir.join("Caddyfile.vpn")).unwrap_or_default();
    let tls_info = parse_caddy_tls_info(&local_caddy, &vpn_caddy);

    let output_path = output_path.unwrap_or_else(|| default_user_config_dir().join("config.json"));
    let out_dir = output_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("invalid output path"))?
        .to_path_buf();
    fs::create_dir_all(&out_dir)?;

    let ovpn_src = ovpn_override.or_else(find_default_ovpn);
    let copied_ovpn = if let Some(src) = ovpn_src {
        let profiles_dir = out_dir.join("profiles");
        fs::create_dir_all(&profiles_dir)?;
        let dest = profiles_dir.join("company-ovpn.ovpn");
        fs::copy(&src, &dest)
            .with_context(|| format!("copy {} -> {}", src.display(), dest.display()))?;
        #[cfg(unix)]
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o600));
        Some(dest)
    } else {
        None
    };

    let mut endpoints_map: BTreeMap<String, EndpointVar> = BTreeMap::new();
    let mut host_to_ep: BTreeMap<String, String> = BTreeMap::new();
    let mut services = Vec::new();

    for svc in &legacy.services {
        let domains: Vec<String> = svc.aliases.iter().map(|a| normalize_domain(a)).collect();
        let tls_domains: Vec<String> = domains
            .iter()
            .filter(|d| tls_info.tls_domains.contains(*d))
            .cloned()
            .collect();
        let needs_strip_hsts = domains
            .iter()
            .any(|d| tls_info.strip_hsts_domains.contains(d));
        let strip_headers = if needs_strip_hsts {
            vec!["Strict-Transport-Security".to_string()]
        } else {
            vec![]
        };

        let local_upstream = templatize_upstream(
            &svc.routes.local.upstream,
            &svc.id,
            "local",
            &mut endpoints_map,
            &mut host_to_ep,
        )?;
        let vpn_upstream = templatize_upstream(
            &svc.routes.vpn.upstream,
            &svc.id,
            "vpn",
            &mut endpoints_map,
            &mut host_to_ep,
        )?;

        let local_prefix = svc
            .routes
            .local
            .path_prefix
            .as_deref()
            .map(normalize_path_prefix)
            .unwrap_or_else(|| {
                if !svc.routes.local.strip_prefix {
                    normalize_path_prefix(&svc.prefix)
                } else {
                    String::new()
                }
            });
        let vpn_prefix = svc
            .routes
            .vpn
            .path_prefix
            .as_deref()
            .map(normalize_path_prefix)
            .unwrap_or_else(|| {
                if !svc.routes.vpn.strip_prefix {
                    normalize_path_prefix(&svc.prefix)
                } else {
                    String::new()
                }
            });

        let open_url = domains.first().map(|d| format!("http://{d}/"));
        let svc_id = if svc.id == "git" {
            "gitlab".to_string()
        } else if svc.id == "maven" {
            "nexus".to_string()
        } else {
            svc.id.clone()
        };

        services.push(ServiceRule {
            id: svc_id,
            name: svc.name.clone(),
            enabled: true,
            domains,
            tls_domains,
            open_url,
            local: HttpRouteTarget {
                upstream: local_upstream,
                path_prefix: local_prefix,
                override_host: svc.routes.local.host_header.clone(),
                strip_response_headers: strip_headers.clone(),
            },
            vpn: HttpRouteTarget {
                upstream: vpn_upstream,
                path_prefix: vpn_prefix,
                override_host: svc.routes.vpn.host_header.clone(),
                strip_response_headers: strip_headers,
            },
        });
    }

    // Preserve preferred ordering for known endpoints
    let preferred = ["vpn-gw", "office-gitlab", "office-nexus"];
    let mut endpoints = Vec::new();
    for id in preferred {
        if let Some(ep) = endpoints_map.remove(id) {
            endpoints.push(ep);
        }
    }
    for (_, ep) in endpoints_map {
        endpoints.push(ep);
    }

    let profile_name = legacy.vpn.as_ref().and_then(|v| v.profile_name.as_deref());
    let username = extract_username(profile_name);
    let connect_timeout = legacy
        .vpn
        .as_ref()
        .and_then(|v| v.connect_timeout_seconds)
        .unwrap_or(30)
        .min(60);
    let disconnect_timeout = legacy
        .vpn
        .as_ref()
        .and_then(|v| v.disconnect_timeout_seconds)
        .unwrap_or(15);

    let quick_links: Vec<QuickLink> = services
        .iter()
        .enumerate()
        .filter_map(|(idx, svc)| {
            let url = svc.open_url.clone()?;
            Some(QuickLink {
                id: svc.id.clone(),
                name: svc.name.clone(),
                visibility: QuickLinkVisibility::Always,
                local_url: url,
                vpn_url: None,
                family: if idx % 2 == 0 {
                    "violet".into()
                } else {
                    "navy".into()
                },
                icon: if svc.id == "nexus" {
                    "cube.box".into()
                } else {
                    "arrow.up.right".into()
                },
                note: String::new(),
            })
        })
        .collect();

    let cfg = AppConfig {
        schema_version: 2,
        proxy: ProxyConfig::default(),
        endpoints,
        vpn: VpnConfig {
            active_profile_id: "company-ovpn".into(),
            connect_timeout_seconds: connect_timeout,
            disconnect_timeout_seconds: disconnect_timeout,
            profiles: vec![VpnProfile {
                id: "company-ovpn".into(),
                name: "公司内网 (OpenVPN)".into(),
                kind: VpnKind::OpenVpnCli,
                ovpn_path: copied_ovpn
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                username,
                keychain_service: DEFAULT_KEYCHAIN_SERVICE.into(),
                openvpn_binary: DEFAULT_OPENVPN_BIN.into(),
                remote_override: None,
                keep_ovpn_routes: true,
                custom_routes: vec![],
            }],
        },
        services,
        host_aliases: vec![],
        quick_links,
    };

    save_config_atomic(&output_path, &cfg)?;
    Ok((output_path, copied_ovpn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_config_and_caddy_tls() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_dir = dir.path().join("legacy");
        fs::create_dir_all(&legacy_dir).unwrap();
        fs::write(
            legacy_dir.join("config.json"),
            r#"{
              "version": 1,
              "vpn": { "profileName": "company-alice", "connectTimeoutSeconds": 45, "disconnectTimeoutSeconds": 20 },
              "services": [
                {
                  "id": "git",
                  "name": "GitLab",
                  "prefix": "/gitlab",
                  "aliases": ["http://gitlab.example.internal/", "http://git.example.internal/"],
                  "routes": {
                    "vpn": { "upstream": "http://10.10.1.10:8900", "stripPrefix": false },
                    "local": { "upstream": "http://10.10.2.10", "stripPrefix": true, "hostHeader": "gitlab.example.internal" }
                  }
                }
              ]
            }"#,
        )
        .unwrap();
        fs::write(
            legacy_dir.join("Caddyfile.local"),
            "https://git.example.internal:8443 {\n\treverse_proxy http://10.10.2.10 {\n\t\theader_down -Strict-Transport-Security\n\t}\n}\n",
        )
        .unwrap();
        let fake_ovpn = dir.path().join("alice.ovpn");
        fs::write(&fake_ovpn, "client\nremote 1.2.3.4 1194\n").unwrap();
        let out_cfg = dir.path().join("v2/config.json");

        let (written, copied) =
            migrate_legacy(Some(legacy_dir), Some(fake_ovpn), Some(out_cfg.clone())).unwrap();
        assert_eq!(written, out_cfg);
        assert!(copied.unwrap().exists());

        let cfg = AppConfig::load_from_path(&out_cfg).unwrap();
        assert_eq!(cfg.vpn.profiles[0].username, "alice");
        assert_eq!(cfg.services[0].tls_domains, vec!["git.example.internal"]);
        assert_eq!(
            cfg.services[0].local.strip_response_headers,
            vec!["Strict-Transport-Security"]
        );
        assert_eq!(cfg.services[0].vpn.upstream, "http://${vpn-git}:8900");
        assert_eq!(cfg.services[0].vpn.path_prefix, "/gitlab");
        assert_eq!(cfg.services[0].local.upstream, "http://${local-git}:80");
    }
}
