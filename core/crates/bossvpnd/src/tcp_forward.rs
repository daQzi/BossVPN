use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::process::Command;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use bossvpn_core::{AppConfig, HostAliasMode, RouteMode};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
struct TargetPair {
    local: String,
    vpn: String,
}

struct ListenerHandle {
    cancel: CancellationToken,
    vip: String,
}

pub struct TcpForwardManager {
    manage_lo0_aliases: bool,
    mode: Arc<ArcSwap<RouteMode>>,
    targets: Arc<ArcSwap<HashMap<(String, u16), TargetPair>>>,
    listeners: Mutex<HashMap<(String, u16), ListenerHandle>>,
    allocated_vips: Mutex<HashSet<String>>,
}

impl TcpForwardManager {
    pub fn new(manage_lo0_aliases: bool) -> Self {
        Self {
            manage_lo0_aliases,
            mode: Arc::new(ArcSwap::from_pointee(RouteMode::Local)),
            targets: Arc::new(ArcSwap::from_pointee(HashMap::new())),
            listeners: Mutex::new(HashMap::new()),
            allocated_vips: Mutex::new(HashSet::new()),
        }
    }

    pub fn set_mode(&self, mode: RouteMode) {
        self.mode.store(Arc::new(mode));
    }

    pub fn listener_count(&self) -> usize {
        self.listeners.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub async fn reconcile(&self, config: &AppConfig) -> Result<()> {
        let mut desired: HashMap<(String, u16), TargetPair> = HashMap::new();
        let mut desired_vips: HashSet<String> = HashSet::new();

        for alias in &config.host_aliases {
            if !alias.enabled || alias.mode != HostAliasMode::TcpProxy {
                continue;
            }
            let (Some(vip), Some(port), Some(local_raw)) = (
                alias.vip.as_ref(),
                alias.listen_port,
                alias.local_target.as_deref(),
            ) else {
                continue;
            };
            let vpn_raw = alias.vpn_target.as_deref().unwrap_or(local_raw);
            let local_target = config.resolved_host_or_target(local_raw)?;
            let vpn_target = config.resolved_host_or_target(vpn_raw)?;
            desired_vips.insert(vip.clone());
            desired.insert(
                (vip.clone(), port),
                TargetPair {
                    local: local_target,
                    vpn: vpn_target,
                },
            );
        }

        // Update targets atomically before starting/stopping listeners
        self.targets.store(Arc::new(desired.clone()));

        // Stop removed listeners
        let mut removed_keys = Vec::new();
        {
            let mut active = self.listeners.lock().unwrap();
            let to_remove: Vec<(String, u16)> = active
                .keys()
                .filter(|k| !desired.contains_key(*k))
                .cloned()
                .collect();
            for key in to_remove {
                if let Some(handle) = active.remove(&key) {
                    handle.cancel.cancel();
                    removed_keys.push(handle.vip);
                }
            }
        }

        // Add new loopback aliases if needed
        if self.manage_lo0_aliases {
            for vip in &desired_vips {
                let needs_add = {
                    let mut vips = self.allocated_vips.lock().unwrap();
                    vips.insert(vip.clone())
                };
                if needs_add {
                    if let Err(e) = add_lo0_alias(vip) {
                        tracing::warn!("failed to add lo0 alias {vip}: {e}");
                        self.allocated_vips.lock().unwrap().remove(vip);
                    }
                }
            }
        }

        // Start newly added listeners
        let to_start: Vec<(String, u16)> = {
            let active = self.listeners.lock().unwrap();
            desired
                .keys()
                .filter(|k| !active.contains_key(*k))
                .cloned()
                .collect()
        };
        for (vip, port) in to_start {
            let bind_addr: SocketAddr = format!("{vip}:{port}")
                .parse()
                .with_context(|| format!("invalid TCP forward bind address {vip}:{port}"))?;
            let listener = TcpListener::bind(bind_addr)
                .await
                .with_context(|| format!("bind TCP forwarder on {bind_addr}"))?;
            let cancel = CancellationToken::new();
            let child_cancel = cancel.clone();
            let key = (vip.clone(), port);
            let mode_ref = Arc::clone(&self.mode);
            let targets_ref = Arc::clone(&self.targets);
            let key_for_task = key.clone();

            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = child_cancel.cancelled() => break,
                        accepted = listener.accept() => {
                            let Ok((mut inbound, _)) = accepted else {
                                continue;
                            };
                            let _ = inbound.set_nodelay(true);
                            let targets = targets_ref.load();
                            let Some(pair) = targets.get(&key_for_task).cloned() else {
                                continue;
                            };
                            let mode = **mode_ref.load();
                            let upstream_addr = match mode {
                                RouteMode::Local => pair.local,
                                RouteMode::Vpn => pair.vpn,
                            };
                            tokio::spawn(async move {
                                match TcpStream::connect(&upstream_addr).await {
                                    Ok(mut outbound) => {
                                        let _ = outbound.set_nodelay(true);
                                        let _ = copy_bidirectional(&mut inbound, &mut outbound).await;
                                    }
                                    Err(e) => {
                                        tracing::warn!("tcp forward connect {upstream_addr} failed: {e}");
                                    }
                                }
                            });
                        }
                    }
                }
            });

            self.listeners.lock().unwrap().insert(
                key,
                ListenerHandle {
                    cancel,
                    vip: vip.clone(),
                },
            );
        }

        // Remove unused loopback aliases
        if self.manage_lo0_aliases {
            let stale: Vec<String> = {
                let mut vips = self.allocated_vips.lock().unwrap();
                let stale: Vec<String> = vips
                    .iter()
                    .filter(|v| !desired_vips.contains(*v))
                    .cloned()
                    .collect();
                for s in &stale {
                    vips.remove(s);
                }
                stale
            };
            for vip in stale {
                let _ = remove_lo0_alias(&vip);
            }
        }

        Ok(())
    }

    pub fn shutdown(&self) {
        if let Ok(mut active) = self.listeners.lock() {
            for (_, handle) in active.drain() {
                handle.cancel.cancel();
            }
        }
        if self.manage_lo0_aliases {
            if let Ok(mut vips) = self.allocated_vips.lock() {
                for vip in vips.drain() {
                    let _ = remove_lo0_alias(&vip);
                }
            }
        }
    }
}

fn add_lo0_alias(ip: &str) -> Result<()> {
    #[cfg(not(target_os = "windows"))]
    {
        let status = Command::new("/sbin/ifconfig")
            .args(["lo0", "alias", ip, "up"])
            .status()
            .context("run ifconfig lo0 alias")?;
        if !status.success() {
            anyhow::bail!("ifconfig lo0 alias {ip} failed: {status}");
        }
    }
    #[cfg(target_os = "windows")]
    {
        // Windows natively routes the entire 127.0.0.0/8 loopback range.
        let _ = ip;
    }
    Ok(())
}

fn remove_lo0_alias(ip: &str) -> Result<()> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("/sbin/ifconfig")
            .args(["lo0", "-alias", ip])
            .status();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = ip;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bossvpn_core::{HostAlias, ProxyConfig, VpnConfig};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_tag_server(tag: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 64];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let mut resp = tag.as_bytes().to_vec();
                    resp.extend_from_slice(&buf[..n]);
                    let _ = s.write_all(&resp).await;
                });
            }
        });
        addr
    }

    #[tokio::test]
    async fn tcp_forward_switches_target_atomically() {
        let local_srv = spawn_tag_server("L:").await;
        let vpn_srv = spawn_tag_server("V:").await;

        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let listen_port = probe.local_addr().unwrap().port();
        drop(probe);

        let mgr = TcpForwardManager::new(false);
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
            services: vec![],
            host_aliases: vec![HostAlias {
                id: "db".into(),
                name: "DB".into(),
                domain: "db.company.local".into(),
                enabled: true,
                mode: HostAliasMode::TcpProxy,
                local_host: None,
                vpn_host: None,
                vip: Some("127.0.0.1".into()),
                listen_port: Some(listen_port),
                local_target: Some(local_srv.to_string()),
                vpn_target: Some(vpn_srv.to_string()),
                note: String::new(),
            }],
            quick_links: vec![],
        };
        mgr.reconcile(&cfg).await.unwrap();
        assert_eq!(mgr.listener_count(), 1);

        let mut c1 = TcpStream::connect(("127.0.0.1", listen_port)).await.unwrap();
        c1.write_all(b"ping").await.unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).await.unwrap();
        assert_eq!(r1, "L:ping");

        mgr.set_mode(RouteMode::Vpn);
        let mut c2 = TcpStream::connect(("127.0.0.1", listen_port)).await.unwrap();
        c2.write_all(b"ping").await.unwrap();
        let mut r2 = String::new();
        c2.read_to_string(&mut r2).await.unwrap();
        assert_eq!(r2, "V:ping");

        mgr.shutdown();
        assert_eq!(mgr.listener_count(), 0);
    }
}
