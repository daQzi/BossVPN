use std::collections::{BTreeSet, VecDeque};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use bossvpn_core::{
    analyze_route_coverage, expand_tilde, parse_ovpn_summary, save_config_atomic, AppConfig,
    DaemonEvent, DaemonStatus, DoctorReport, LogEntry, LogLevel, LogSource, RouteMode,
    RuntimeSnapshot, SecretString, VpnRouteEntry, DAEMON_VERSION,
};
use bossvpn_core::routes::effective_vpn_routes;
use chrono::Local;
use ipnet::Ipv4Net;
use tokio::sync::{broadcast, mpsc, Mutex};

use crate::doctor::run_doctor;
use crate::hosts::HostsManager;
use crate::proxy::ProxyEngine;
use crate::tcp_forward::TcpForwardManager;
use crate::tls::LocalCaManager;
use crate::tunnel::{TunnelAdapter, TunnelCredentials, TunnelEvent};

const MAX_LOG_ENTRIES: usize = 1000;

struct InnerState {
    config: AppConfig,
    status: DaemonStatus,
    frp_active: bool,
    generation: u64,
    active_route: RouteMode,
    active_profile_id: Option<String>,
    tunnel_ip: Option<String>,
    utun_interface: Option<String>,
    connected_since_epoch: Option<i64>,
    bytes_in: u64,
    bytes_out: u64,
    rate_in_bps: u64,
    rate_out_bps: u64,
    last_traffic_at: Option<Instant>,
    last_error: Option<String>,
    ovpn_routes: Vec<Ipv4Net>,
    hosts_synced: bool,
    logs: VecDeque<LogEntry>,
}

pub struct DaemonStateMachine {
    pub config_path: PathBuf,
    pub proxy: Arc<ProxyEngine>,
    pub tcp_forward: Arc<TcpForwardManager>,
    pub hosts: HostsManager,
    pub ca: Option<Arc<LocalCaManager>>,
    pub tunnel: Arc<dyn TunnelAdapter>,
    inner: Mutex<InnerState>,
    lifecycle: Mutex<()>,
    #[cfg(target_os = "macos")]
    frp: crate::tunnel::frp::FrpAdapter,
    events_tx: broadcast::Sender<DaemonEvent>,
}

fn load_ovpn_routes(config: &AppConfig) -> Vec<Ipv4Net> {
    let Some(profile) = config.active_profile() else {
        return vec![];
    };
    if profile.ovpn_path.is_empty() {
        return vec![];
    }
    let path = expand_tilde(&profile.ovpn_path);
    match fs::read_to_string(&path) {
        Ok(content) => parse_ovpn_summary(&content).parsed_routes(),
        Err(_) => vec![],
    }
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_ts_str() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

impl DaemonStateMachine {
    pub async fn initialize(
        config_path: PathBuf,
        config: AppConfig,
        proxy: Arc<ProxyEngine>,
        tcp_forward: Arc<TcpForwardManager>,
        hosts: HostsManager,
        ca: Option<Arc<LocalCaManager>>,
        tunnel: Arc<dyn TunnelAdapter>,
    ) -> Result<Arc<Self>> {
        let ovpn_routes = load_ovpn_routes(&config);
        proxy.reload(&config)?;
        proxy.set_mode(RouteMode::Local);
        tcp_forward.reconcile(&config).await?;
        tcp_forward.set_mode(RouteMode::Local);

        let hosts_synced = match hosts.sync(&config, RouteMode::Local) {
            Ok(synced) => synced,
            Err(e) => {
                tracing::warn!("initial hosts sync failed: {e}");
                false
            }
        };

        let (events_tx, _) = broadcast::channel(512);
        let active_profile_id = config.active_profile().map(|p| p.id.clone());

        let sm = Arc::new(Self {
            config_path,
            proxy,
            tcp_forward,
            hosts,
            ca,
            tunnel,
            lifecycle: Mutex::new(()),
            #[cfg(target_os = "macos")]
            frp: Default::default(),
            inner: Mutex::new(InnerState {
                frp_active: false,
                generation: 0,
                config,
                status: DaemonStatus::LocalReady,
                active_route: RouteMode::Local,
                active_profile_id,
                tunnel_ip: None,
                utun_interface: None,
                connected_since_epoch: None,
                bytes_in: 0,
                bytes_out: 0,
                rate_in_bps: 0,
                rate_out_bps: 0,
                last_traffic_at: None,
                last_error: None,
                ovpn_routes,
                hosts_synced,
                logs: VecDeque::with_capacity(MAX_LOG_ENTRIES),
            }),
            events_tx,
        });

        sm.push_log(LogSource::Daemon, LogLevel::Info, "BossVPN daemon initialized (LOCAL_READY)")
            .await;
        Ok(sm)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DaemonEvent> {
        self.events_tx.subscribe()
    }

    fn build_snapshot(&self, st: &InnerState) -> RuntimeSnapshot {
        let (eff, uncovered) = if st.frp_active {
            (Vec::new(), Vec::new()) // FRP owns its routes, independent of the .ovpn file.
        } else {
            (effective_vpn_routes(&st.config, &st.ovpn_routes),
             analyze_route_coverage(&st.config, &st.ovpn_routes))
        };
        RuntimeSnapshot {
            status: st.status,
            frp_active: cfg!(target_os = "macos").then_some(st.frp_active),
            active_route: st.active_route,
            active_profile_id: if st.frp_active { None } else { st.active_profile_id.clone() },
            tunnel_ip: st.tunnel_ip.clone(),
            utun_interface: st.utun_interface.clone(),
            connected_since_epoch: st.connected_since_epoch,
            bytes_in: st.bytes_in,
            bytes_out: st.bytes_out,
            rate_in_bps: st.rate_in_bps,
            rate_out_bps: st.rate_out_bps,
            last_error: st.last_error.clone(),
            ovpn_routes: st.ovpn_routes.iter().map(ToString::to_string).collect(),
            effective_vpn_routes: eff.iter().map(ToString::to_string).collect(),
            uncovered_targets: uncovered,
            proxy_http_listening: self.proxy.http_listening(),
            proxy_https_listening: self.proxy.https_listening(),
            tcp_listeners: self.tcp_forward.listener_count(),
            hosts_synced: st.hosts_synced,
            daemon_version: DAEMON_VERSION.to_string(),
        }
    }

    pub async fn snapshot(&self) -> RuntimeSnapshot {
        let st = self.inner.lock().await;
        self.build_snapshot(&st)
    }

    pub async fn get_config(&self) -> AppConfig {
        self.inner.lock().await.config.clone()
    }

    pub async fn recent_logs(&self, limit: usize) -> Vec<LogEntry> {
        let st = self.inner.lock().await;
        let count = limit.min(st.logs.len());
        st.logs.iter().skip(st.logs.len() - count).cloned().collect()
    }

    pub async fn flclash_rules(&self) -> String {
        let st = self.inner.lock().await;
        if st.frp_active {
            return String::new();
        }
        bossvpn_core::generate_flclash_rules(&st.config, &st.ovpn_routes)
    }

    pub async fn push_log(&self, source: LogSource, level: LogLevel, line: impl Into<String>) {
        let entry = LogEntry {
            source,
            level,
            ts: now_ts_str(),
            line: line.into(),
        };
        let mut st = self.inner.lock().await;
        if st.logs.len() >= MAX_LOG_ENTRIES {
            st.logs.pop_front();
        }
        st.logs.push_back(entry.clone());
        let _ = self.events_tx.send(DaemonEvent::LogLine(entry));
    }

    fn apply_route_mode_locked(&self, st: &mut InnerState, mode: RouteMode) {
        st.active_route = mode;
        self.proxy.set_mode(mode);
        self.tcp_forward.set_mode(mode);
        if self.hosts.enabled {
            match self.hosts.sync(&st.config, mode) {
                Ok(synced) => st.hosts_synced = synced,
                Err(e) => tracing::warn!("hosts sync during mode switch failed: {e}"),
            }
        }
    }

    pub async fn connect(
        self: &Arc<Self>,
        profile_id: Option<String>,
        username: Option<String>,
        password: Option<SecretString>,
    ) -> Result<RuntimeSnapshot> {
        let _transition = self.lifecycle.lock().await;
        let (profile, ovpn_source) = {
            let mut st = self.inner.lock().await;
            anyhow::ensure!(!st.frp_active && st.status != DaemonStatus::Disconnecting, "请先断开当前 VPN");
            if matches!(
                st.status,
                DaemonStatus::Connecting | DaemonStatus::VpnReady | DaemonStatus::Reconnecting
            ) {
                return Ok(self.build_snapshot(&st));
            }
            let target_id = profile_id
                .or_else(|| Some(st.config.vpn.active_profile_id.clone()))
                .ok_or_else(|| anyhow::anyhow!("No active VPN profile configured"))?;
            let profile = st
                .config
                .vpn
                .profiles
                .iter()
                .find(|p| p.id == target_id)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("VPN profile '{target_id}' not found"))?;
            if profile.ovpn_path.is_empty() {
                anyhow::bail!("VPN profile '{}' has no ovpnPath configured", profile.id);
            }
            let ovpn_path = expand_tilde(&profile.ovpn_path);
            let source = fs::read_to_string(&ovpn_path)
                .with_context(|| format!("read .ovpn file {}", ovpn_path.display()))?;

            st.ovpn_routes = parse_ovpn_summary(&source).parsed_routes();
            st.active_profile_id = Some(profile.id.clone());
            (profile, source)
        };

        let creds = match (username.filter(|u| !u.is_empty()).or_else(|| {
            if profile.username.is_empty() {
                None
            } else {
                Some(profile.username.clone())
            }
        }), password) {
            (Some(u), Some(p)) => Some(TunnelCredentials {
                username: u,
                password: p.0.clone(),
            }),
            _ => None,
        };

        self.push_log(
            LogSource::Daemon,
            LogLevel::Info,
            format!("Starting OpenVPN tunnel for profile '{}'", profile.name),
        )
        .await;

        self.start_session(false, |tx| self.tunnel.start(&profile, &ovpn_source, creds, tx)).await
    }

    #[cfg(target_os = "macos")]
    pub async fn connect_frp(self: &Arc<Self>, insecure: bool) -> Result<RuntimeSnapshot> {
        let _transition = self.lifecycle.lock().await;
        let status = self.inner.lock().await.status;
        anyhow::ensure!(
            matches!(status, DaemonStatus::LocalReady | DaemonStatus::Degraded)
                && !self.tunnel.is_running().await && !self.frp.is_running().await,
            "请先断开当前 VPN，等待路由还原"
        );
        self.push_log(LogSource::Daemon, LogLevel::Info, "正在启动 FRP VPN").await;
        self.start_session(true, |tx| self.frp.start(&self.config_path, insecure, tx)).await
    }

    async fn stop_session(&self, timeout: u64) -> Result<()> {
        #[cfg(target_os = "macos")]
        if self.inner.lock().await.frp_active {
            return self.frp.stop(timeout).await;
        }
        self.tunnel.stop(timeout).await
    }

    async fn start_session<F>(
        self: &Arc<Self>,
        frp: bool,
        start: impl FnOnce(mpsc::Sender<TunnelEvent>) -> F,
    ) -> Result<RuntimeSnapshot>
    where
        F: std::future::Future<Output = Result<()>>,
    {
        let (connect_timeout, generation) = {
            let mut st = self.inner.lock().await;
            st.generation += 1;
            st.frp_active = frp;
            st.status = DaemonStatus::Connecting;
            st.last_error = None;
            let _ = self.events_tx.send(DaemonEvent::StateChanged(self.build_snapshot(&st)));
            (st.config.vpn.connect_timeout_seconds, st.generation)
        };
        let (tx, mut rx) = mpsc::channel::<TunnelEvent>(128);
        if let Err(e) = start(tx).await {
            let mut st = self.inner.lock().await;
            st.status = DaemonStatus::Degraded;
            st.frp_active = false;
            st.last_error = Some(e.to_string());
            self.apply_route_mode_locked(&mut st, RouteMode::Local);
            let snap = self.build_snapshot(&st);
            let _ = self.events_tx.send(DaemonEvent::StateChanged(snap));
            return Err(e);
        }

        let sm = Arc::clone(self);
        tokio::spawn(async move {
            let connect_deadline = tokio::time::sleep(std::time::Duration::from_secs(connect_timeout));
            tokio::pin!(connect_deadline);
            let mut reached_connected = false;

            loop {
                tokio::select! {
                    _ = &mut connect_deadline, if !reached_connected => {
                        let _transition = sm.lifecycle.lock().await;
                        if sm.inner.lock().await.generation != generation { break; }
                        if let Err(e) = sm.stop_session(10).await {
                            let mut st = sm.inner.lock().await;
                            st.status = DaemonStatus::Disconnecting;
                            st.last_error = Some(e.to_string());
                            let _ = sm.events_tx.send(DaemonEvent::StateChanged(sm.build_snapshot(&st)));
                            reached_connected = true;
                            continue;
                        }
                        let mut st = sm.inner.lock().await;
                        st.frp_active = false;
                        st.status = DaemonStatus::Degraded;
                        st.last_error = Some(format!("VPN 在 {connect_timeout} 秒内未完成连接，已回退本地线路"));
                        sm.apply_route_mode_locked(&mut st, RouteMode::Local);
                        st.tunnel_ip = None;
                        st.utun_interface = None;
                        st.connected_since_epoch = None;
                        let snap = sm.build_snapshot(&st);
                        let _ = sm.events_tx.send(DaemonEvent::StateChanged(snap));
                        break;
                    }
                    maybe_ev = rx.recv() => {
                        let Some(ev) = maybe_ev else {
                            break;
                        };
                        // Old readers can finish after a switch. Never apply their routes to a new session.
                        let _transition = sm.lifecycle.lock().await;
                        if sm.inner.lock().await.generation != generation { break; }
                        match ev {
                            TunnelEvent::Connecting { detail } => {
                                sm.push_log(LogSource::Openvpn, LogLevel::Info, detail).await;
                            }
                            TunnelEvent::Connected { tunnel_ip, utun } => {
                                reached_connected = true;
                                let mut st = sm.inner.lock().await;
                                if st.status == DaemonStatus::Disconnecting { continue; }
                                st.tunnel_ip = (!frp).then(|| tunnel_ip.clone());
                                st.utun_interface = utun.clone();
                                st.connected_since_epoch = Some(now_epoch());
                                st.status = DaemonStatus::VpnReady;
                                st.last_error = None;
                                st.bytes_in = 0;
                                st.bytes_out = 0;
                                st.last_traffic_at = Some(Instant::now());
                                sm.apply_route_mode_locked(&mut st, RouteMode::Vpn);
                                let snap = sm.build_snapshot(&st);
                                let _ = sm.events_tx.send(DaemonEvent::StateChanged(snap));
                                drop(st);
                                sm.push_log(
                                    LogSource::Daemon,
                                    LogLevel::Info,
                                    if frp { "FRP VPN 已就绪".into() } else {
                                        format!("VPN connected: IP={tunnel_ip} iface={}", utun.unwrap_or_else(|| "unknown".into()))
                                    },
                                ).await;
                            }
                            TunnelEvent::Reconnecting { detail } => {
                                let mut st = sm.inner.lock().await;
                                if st.status == DaemonStatus::VpnReady {
                                    st.status = DaemonStatus::Reconnecting;
                                    let snap = sm.build_snapshot(&st);
                                    let _ = sm.events_tx.send(DaemonEvent::StateChanged(snap));
                                }
                                drop(st);
                                sm.push_log(LogSource::Openvpn, LogLevel::Warn, format!("Reconnecting: {detail}")).await;
                            }
                            TunnelEvent::AuthFailed { reason } => {
                                let mut st = sm.inner.lock().await;
                                st.status = DaemonStatus::Degraded;
                                st.last_error = Some(reason.clone());
                                st.tunnel_ip = None;
                                st.utun_interface = None;
                                st.connected_since_epoch = None;
                                sm.apply_route_mode_locked(&mut st, RouteMode::Local);
                                let snap = sm.build_snapshot(&st);
                                let _ = sm.events_tx.send(DaemonEvent::StateChanged(snap));
                                drop(st);
                                sm.push_log(LogSource::Openvpn, LogLevel::Error, reason).await;
                                break;
                            }
                            TunnelEvent::Traffic { bytes_in, bytes_out } => {
                                let mut st = sm.inner.lock().await;
                                let now = Instant::now();
                                let elapsed = st
                                    .last_traffic_at
                                    .map(|t| now.duration_since(t).as_secs_f64())
                                    .unwrap_or(0.0);
                                if elapsed > 0.1 {
                                    let din = bytes_in.saturating_sub(st.bytes_in);
                                    let dout = bytes_out.saturating_sub(st.bytes_out);
                                    st.rate_in_bps = (din as f64 / elapsed) as u64;
                                    st.rate_out_bps = (dout as f64 / elapsed) as u64;
                                }
                                st.bytes_in = bytes_in;
                                st.bytes_out = bytes_out;
                                st.last_traffic_at = Some(now);
                                let _ = sm.events_tx.send(DaemonEvent::TrafficTick {
                                    bytes_in,
                                    bytes_out,
                                    rate_in_bps: st.rate_in_bps,
                                    rate_out_bps: st.rate_out_bps,
                                });
                            }
                            TunnelEvent::Log { level, line } => {
                                sm.push_log(LogSource::Openvpn, level, line).await;
                            }
                            TunnelEvent::Exited { reason } => {
                                let mut st = sm.inner.lock().await;
                                st.frp_active = false;
                                let was_disconnecting = st.status == DaemonStatus::Disconnecting;
                                st.tunnel_ip = None;
                                st.utun_interface = None;
                                st.connected_since_epoch = None;
                                st.rate_in_bps = 0;
                                st.rate_out_bps = 0;
                                sm.apply_route_mode_locked(&mut st, RouteMode::Local);
                                if !was_disconnecting && reason.is_some() {
                                    st.status = DaemonStatus::Degraded;
                                    st.last_error = reason.clone();
                                } else if st.status != DaemonStatus::Degraded {
                                    st.status = DaemonStatus::LocalReady;
                                }
                                let snap = sm.build_snapshot(&st);
                                let _ = sm.events_tx.send(DaemonEvent::StateChanged(snap));
                                drop(st);
                                if let Some(r) = reason {
                                    let source = if frp { LogSource::Daemon } else { LogSource::Openvpn };
                                    sm.push_log(source, LogLevel::Error, format!("Exited: {r}")).await;
                                } else {
                                    sm.push_log(LogSource::Daemon, LogLevel::Info, "Tunnel exited cleanly, route=local").await;
                                }
                                break;
                            }
                        }
                    }
                }
            }
        });

        Ok(self.snapshot().await)
    }

    pub async fn disconnect(&self) -> Result<RuntimeSnapshot> {
        let _transition = self.lifecycle.lock().await;
        let timeout = {
            let mut st = self.inner.lock().await;
            st.status = DaemonStatus::Disconnecting;
            // Stop sending new connections to the tunnel before tearing it down.
            self.apply_route_mode_locked(&mut st, RouteMode::Local);
            let snap = self.build_snapshot(&st);
            let _ = self.events_tx.send(DaemonEvent::StateChanged(snap));
            st.config.vpn.disconnect_timeout_seconds
        };

        self.stop_session(timeout).await?;

        let snap = {
            let mut st = self.inner.lock().await;
            st.generation += 1;
            st.frp_active = false;
            st.status = DaemonStatus::LocalReady;
            st.tunnel_ip = None;
            st.utun_interface = None;
            st.connected_since_epoch = None;
            st.rate_in_bps = 0;
            st.rate_out_bps = 0;
            st.last_error = None;
            let snap = self.build_snapshot(&st);
            let _ = self.events_tx.send(DaemonEvent::StateChanged(snap.clone()));
            snap
        };
        self.push_log(LogSource::Daemon, LogLevel::Info, "Disconnected (LOCAL_READY)")
            .await;
        Ok(snap)
    }

    pub async fn save_config(&self, mut new_config: AppConfig) -> Result<RuntimeSnapshot> {
        new_config.normalize();
        new_config.validate()?;
        save_config_atomic(&self.config_path, &new_config)?;

        let (prev_eff, new_eff, utun_opt) = {
            let mut st = self.inner.lock().await;
            let prev_eff: BTreeSet<Ipv4Net> =
                effective_vpn_routes(&st.config, &st.ovpn_routes)
                    .into_iter()
                    .collect();

            self.proxy.reload(&new_config)?;
            self.tcp_forward.reconcile(&new_config).await?;
            st.ovpn_routes = load_ovpn_routes(&new_config);
            let new_eff: BTreeSet<Ipv4Net> =
                effective_vpn_routes(&new_config, &st.ovpn_routes)
                    .into_iter()
                    .collect();
            let active_mode = st.active_route;
            st.config = new_config;
            st.active_profile_id = st.config.active_profile().map(|p| p.id.clone());
            if self.hosts.enabled {
                match self.hosts.sync(&st.config, active_mode) {
                    Ok(synced) => st.hosts_synced = synced,
                    Err(e) => tracing::warn!("hosts sync after config save failed: {e}"),
                }
            }
            if st.status == DaemonStatus::Degraded && st.active_route == RouteMode::Local {
                st.status = DaemonStatus::LocalReady;
                st.last_error = None;
            }
            let utun_opt = if !st.frp_active && st.status == DaemonStatus::VpnReady {
                st.utun_interface.clone()
            } else {
                None
            };
            (prev_eff, new_eff, utun_opt)
        };

        if let Some(utun) = utun_opt {
            let added: Vec<Ipv4Net> = new_eff.difference(&prev_eff).copied().collect();
            let removed: Vec<Ipv4Net> = prev_eff.difference(&new_eff).copied().collect();
            if !added.is_empty() || !removed.is_empty() {
                if let Err(e) = self.tunnel.apply_live_routes(&utun, &added, &removed).await {
                    self.push_log(
                        LogSource::Daemon,
                        LogLevel::Warn,
                        format!("Hot route apply failed: {e}"),
                    )
                    .await;
                } else {
                    self.push_log(
                        LogSource::Daemon,
                        LogLevel::Info,
                        format!(
                            "Hot-updated utun routes on {utun}: +{} -{}",
                            added.len(),
                            removed.len()
                        ),
                    )
                    .await;
                }
            }
        }

        let _ = self.events_tx.send(DaemonEvent::ConfigReloaded);
        let snap = self.snapshot().await;
        let _ = self.events_tx.send(DaemonEvent::StateChanged(snap.clone()));
        self.push_log(LogSource::Daemon, LogLevel::Info, "Configuration saved and hot-reloaded")
            .await;
        Ok(snap)
    }

    pub async fn import_ovpn(
        &self,
        profile_id: String,
        name: Option<String>,
        content: String,
        username: Option<String>,
    ) -> Result<RuntimeSnapshot> {
        let profile_dir = self
            .config_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("profiles");
        fs::create_dir_all(&profile_dir)?;
        let safe_id: String = profile_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect();
        if safe_id.is_empty() {
            anyhow::bail!("Invalid profileId for .ovpn import");
        }
        let dest = profile_dir.join(format!("{safe_id}.ovpn"));
        fs::write(&dest, &content)?;
        #[cfg(unix)]
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o600));

        let mut cfg = self.get_config().await;
        if let Some(existing) = cfg.vpn.profiles.iter_mut().find(|p| p.id == safe_id) {
            existing.ovpn_path = dest.to_string_lossy().to_string();
            if let Some(n) = name {
                existing.name = n;
            }
            if let Some(u) = username {
                existing.username = u;
            }
        } else {
            cfg.vpn.profiles.push(bossvpn_core::VpnProfile {
                id: safe_id.clone(),
                name: name.unwrap_or_else(|| safe_id.clone()),
                kind: bossvpn_core::VpnKind::OpenVpnCli,
                ovpn_path: dest.to_string_lossy().to_string(),
                username: username.unwrap_or_default(),
                keychain_service: bossvpn_core::DEFAULT_KEYCHAIN_SERVICE.to_string(),
                openvpn_binary: bossvpn_core::DEFAULT_OPENVPN_BIN.to_string(),
                remote_override: None,
                keep_ovpn_routes: true,
                custom_routes: vec![],
            });
            cfg.vpn.active_profile_id = safe_id;
        }
        self.save_config(cfg).await
    }

    pub async fn add_vpn_route(
        &self,
        profile_id: Option<String>,
        cidr: String,
        note: Option<String>,
    ) -> Result<RuntimeSnapshot> {
        let parsed: Ipv4Net = cidr
            .trim()
            .parse()
            .with_context(|| format!("Invalid CIDR '{cidr}'"))?;
        let normalized_cidr = parsed.trunc().to_string();

        let mut cfg = self.get_config().await;
        let target_id = profile_id.unwrap_or_else(|| cfg.vpn.active_profile_id.clone());
        let profile = cfg
            .vpn
            .profiles
            .iter_mut()
            .find(|p| p.id == target_id)
            .ok_or_else(|| anyhow::anyhow!("Profile '{target_id}' not found"))?;
        if let Some(existing) = profile
            .custom_routes
            .iter_mut()
            .find(|r| r.cidr == normalized_cidr)
        {
            existing.enabled = true;
            if let Some(n) = note {
                existing.note = n;
            }
        } else {
            profile.custom_routes.push(VpnRouteEntry {
                cidr: normalized_cidr,
                note: note.unwrap_or_default(),
                enabled: true,
            });
        }
        self.save_config(cfg).await
    }

    pub async fn doctor(&self) -> DoctorReport {
        let st = self.inner.lock().await;
        let mut report = run_doctor(
            &st.config,
            &st.ovpn_routes,
            self.proxy.http_listening(),
            self.proxy.https_listening(),
            &self.hosts,
            st.active_route,
            self.ca.as_deref(),
        );
        if st.frp_active {
            report.checks.retain(|check| !matches!(check.id.as_str(), "route-coverage" | "openvpn-bin"));
        }
        report
    }

    pub async fn shutdown(&self) {
        let _ = self.disconnect().await;
        self.tcp_forward.shutdown();
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::tunnel::openvpn_cli::OpenVpnCliAdapter;
    use tokio::process::Command;
    use tokio::time::{timeout, Duration};

    #[tokio::test]
    async fn exclusive_tunnels_wait_for_frp_cleanup_and_ignore_late_events() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig::company_default_template();
        config.active_profile_mut().unwrap().custom_routes.push(VpnRouteEntry {
            cidr: "10.22.0.0/16".into(), note: String::new(), enabled: true,
        });
        let sm = DaemonStateMachine::initialize(
            dir.path().join("config.json"), config, Arc::new(ProxyEngine::new(None).unwrap()),
            Arc::new(TcpForwardManager::new(false)),
            HostsManager { enabled: false, ..HostsManager::system_default() }, None,
            Arc::new(OpenVpnCliAdapter::new(dir.path().to_owned(), false))
        ).await.unwrap();
        let (tx, old_rx) = tokio::sync::oneshot::channel();
        sm.start_session(false, |events| async {
            tx.send(events).unwrap();
            Ok(())
        }).await.unwrap();
        let old = old_rx.await.unwrap();
        assert!(sm.connect_frp(false).await.is_err());
        sm.disconnect().await.unwrap();

        let mut mock = Command::new("/bin/sh");
        mock.current_dir(dir.path()).args(["-c",
            "trap 'touch restored; exit 0' INT; echo '已就绪，内网网段' >&2; while :; do sleep 1; done"]);
        let mut updates = sm.subscribe();
        sm.start_session(true, |tx| sm.frp.launch(mock, tx)).await.unwrap();
        timeout(Duration::from_secs(4), async {
            loop {
                if let DaemonEvent::StateChanged(snap) = updates.recv().await.unwrap() {
                    if snap.status == DaemonStatus::VpnReady {
                        assert_eq!(snap.frp_active, Some(true));
                        assert!(snap.effective_vpn_routes.is_empty());
                        break;
                    }
                }
            }
        }).await.unwrap();
        assert!(sm.connect(None, None, None).await.unwrap_err().to_string().contains("断开"));
        let _ = old.send(TunnelEvent::Exited { reason: Some("old".into()) }).await;
        old.closed().await;
        assert_eq!(sm.snapshot().await.active_route, RouteMode::Vpn);
        let snap = sm.disconnect().await.unwrap();
        assert!(dir.path().join("restored").exists());
        assert_eq!(snap.active_route, RouteMode::Local);
        assert_eq!(snap.frp_active, Some(false));
        assert_eq!(snap.effective_vpn_routes, ["10.22.0.0/16"]);
    }
}
