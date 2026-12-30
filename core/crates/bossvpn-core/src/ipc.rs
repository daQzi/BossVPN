use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::config::AppConfig;
use crate::routes::UncoveredTarget;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RouteMode {
    Local,
    Vpn,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DaemonStatus {
    LocalReady,
    Connecting,
    VpnReady,
    Reconnecting,
    Disconnecting,
    Degraded,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogSource {
    Daemon,
    Openvpn,
    Proxy,
    Hosts,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub source: LogSource,
    pub level: LogLevel,
    pub ts: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub status: DaemonStatus,
    /// Absent on daemons without the macOS FRP adapter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frp_active: Option<bool>,
    pub active_route: RouteMode,
    pub active_profile_id: Option<String>,
    pub tunnel_ip: Option<String>,
    pub utun_interface: Option<String>,
    pub connected_since_epoch: Option<i64>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub rate_in_bps: u64,
    pub rate_out_bps: u64,
    pub last_error: Option<String>,
    pub ovpn_routes: Vec<String>,
    pub effective_vpn_routes: Vec<String>,
    pub uncovered_targets: Vec<UncoveredTarget>,
    pub proxy_http_listening: bool,
    pub proxy_https_listening: bool,
    pub tcp_listeners: usize,
    pub hosts_synced: bool,
    pub daemon_version: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DoctorStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheck {
    pub id: String,
    pub title: String,
    pub status: DoctorStatus,
    pub detail: String,
    #[serde(default)]
    pub fix_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub generated_at: String,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct SecretString(pub String);

impl std::fmt::Debug for SecretString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcRequest {
    pub id: u64,
    #[serde(flatten)]
    pub method: RpcMethod,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "camelCase")]
pub enum RpcMethod {
    GetState,
    Connect {
        profile_id: Option<String>,
        username: Option<String>,
        password: Option<SecretString>,
    },
    #[cfg(target_os = "macos")]
    ConnectFrp {
        #[serde(default)]
        insecure: bool,
    },
    Disconnect,
    GetConfig,
    SaveConfig {
        config: Box<AppConfig>,
    },
    ImportOvpn {
        profile_id: String,
        name: Option<String>,
        content: String,
        username: Option<String>,
    },
    AddVpnRoute {
        profile_id: Option<String>,
        cidr: String,
        note: Option<String>,
    },
    Doctor,
    GetFlClashRules,
    GetRecentLogs {
        limit: Option<usize>,
    },
    SubscribeEvents,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RpcResponse {
    pub fn success<T: Serialize>(id: u64, value: &T) -> Self {
        Self {
            id,
            ok: true,
            result: serde_json::to_value(value).ok(),
            error: None,
        }
    }

    pub fn failure(id: u64, message: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(message.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum DaemonEvent {
    StateChanged(RuntimeSnapshot),
    TrafficTick {
        bytes_in: u64,
        bytes_out: u64,
        rate_in_bps: u64,
        rate_out_bps: u64,
    },
    LogLine(LogEntry),
    ConfigReloaded,
}
