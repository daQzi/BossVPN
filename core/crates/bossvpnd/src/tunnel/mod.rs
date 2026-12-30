pub mod openvpn_cli;
#[cfg(target_os = "macos")]
pub mod frp;

use anyhow::Result;
use async_trait::async_trait;
use bossvpn_core::{LogLevel, VpnProfile};
use ipnet::Ipv4Net;
use tokio::sync::mpsc;
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct TunnelCredentials {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone)]
pub enum TunnelEvent {
    Connecting { detail: String },
    Connected { tunnel_ip: String, utun: Option<String> },
    Reconnecting { detail: String },
    AuthFailed { reason: String },
    Exited { reason: Option<String> },
    Traffic { bytes_in: u64, bytes_out: u64 },
    Log { level: LogLevel, line: String },
}

#[async_trait]
pub trait TunnelAdapter: Send + Sync {
    async fn start(
        &self,
        profile: &VpnProfile,
        ovpn_source: &str,
        creds: Option<TunnelCredentials>,
        events: mpsc::Sender<TunnelEvent>,
    ) -> Result<()>;

    async fn stop(&self, timeout_seconds: u64) -> Result<()>;

    async fn apply_live_routes(
        &self,
        utun: &str,
        added: &[Ipv4Net],
        removed: &[Ipv4Net],
    ) -> Result<()>;

    async fn is_running(&self) -> bool;
}
