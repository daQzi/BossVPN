pub mod config;
pub mod ipc;
pub mod ovpn;
pub mod routes;

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_SOCKET_PATH: &str = "/var/run/bossvpn/daemon.sock";
#[cfg(target_os = "windows")]
pub const DEFAULT_SOCKET_PATH: &str = r"\\.\pipe\bossvpn-daemon";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_RUNTIME_DIR: &str = "/var/run/bossvpn";
#[cfg(target_os = "windows")]
pub const DEFAULT_RUNTIME_DIR: &str = r"C:\ProgramData\BossVPN\run";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_CA_DIR: &str = "/Library/Application Support/BossVPN/ca";
#[cfg(target_os = "windows")]
pub const DEFAULT_CA_DIR: &str = r"C:\ProgramData\BossVPN\ca";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_HOSTS_FILE: &str = "/etc/hosts";
#[cfg(target_os = "windows")]
pub const DEFAULT_HOSTS_FILE: &str = r"C:\Windows\System32\drivers\etc\hosts";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_BACKUP_ROOT: &str = "/var/backups/company-network";
#[cfg(target_os = "windows")]
pub const DEFAULT_BACKUP_ROOT: &str = r"C:\ProgramData\BossVPN\backups";

pub const DEFAULT_DAEMON_LIBEXEC_DIR: &str = "/usr/local/libexec/bossvpn";
#[cfg(target_os = "macos")]
pub const FRP_DIR: &str = "/Library/Application Support/BossVPN/frp";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_DAEMON_BIN: &str = "/usr/local/libexec/bossvpn/bossvpnd";
#[cfg(target_os = "windows")]
pub const DEFAULT_DAEMON_BIN: &str = r"C:\Program Files\BossVPN\bossvpnd.exe";

pub const DEFAULT_LEGACY_DAEMON_BIN: &str = "/usr/local/libexec/bossvpnd";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_BUNDLED_OPENVPN_BIN: &str = "/usr/local/libexec/bossvpn/openvpn";
#[cfg(target_os = "windows")]
pub const DEFAULT_BUNDLED_OPENVPN_BIN: &str = r"C:\Program Files\BossVPN\openvpn\openvpn.exe";

pub const DEFAULT_WINDOWS_SERVICE_NAME: &str = "BossVPNService";
pub const DEFAULT_DAEMON_PLIST: &str = "/Library/LaunchDaemons/com.bossvpn.daemon.plist";
pub const DEFAULT_DAEMON_LABEL: &str = "com.bossvpn.daemon";
pub const DEFAULT_KEYCHAIN_SERVICE: &str = "com.bossvpn.vpn";

#[cfg(not(target_os = "windows"))]
pub const DEFAULT_OPENVPN_BIN: &str = "/opt/homebrew/opt/openvpn/sbin/openvpn";
#[cfg(target_os = "windows")]
pub const DEFAULT_OPENVPN_BIN: &str = r"C:\Program Files\OpenVPN\bin\openvpn.exe";

pub const DEFAULT_CLI_INSTALL_PATH: &str = "/usr/local/bin/bossvpn";
pub const DEFAULT_CLI_MARKER_PATH: &str = "/usr/local/libexec/bossvpn/.installed-cli";
pub const HOSTS_BEGIN_MARKER: &str = "# BEGIN BOSSVPN HOSTS";
pub const HOSTS_END_MARKER: &str = "# END BOSSVPN HOSTS";
pub const LEGACY_HOSTS_BEGIN_MARKER: &str = "# BEGIN COMPANY NETWORK HOSTS";
pub const LEGACY_HOSTS_END_MARKER: &str = "# END COMPANY NETWORK HOSTS";

#[cfg(not(target_os = "windows"))]
pub const HOSTS_STATE_PATH: &str = "/etc/bossvpn.hosts";
#[cfg(target_os = "windows")]
pub const HOSTS_STATE_PATH: &str = r"C:\ProgramData\BossVPN\bossvpn.hosts";

#[cfg(not(target_os = "windows"))]
pub const HOSTS_ORIGINAL_PATH: &str = "/etc/bossvpn.hosts.original";
#[cfg(target_os = "windows")]
pub const HOSTS_ORIGINAL_PATH: &str = r"C:\ProgramData\BossVPN\bossvpn.hosts.original";

pub const LEGACY_HOSTS_ORIGINAL_PATH: &str = "/etc/company-network.hosts.original";
pub const CA_COMMON_NAME: &str = "BossVPN Local CA";
pub const DAEMON_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn resolve_openvpn_binary(configured: &str) -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        candidates.push(std::path::PathBuf::from(trimmed));
    }
    candidates.push(std::path::PathBuf::from(DEFAULT_BUNDLED_OPENVPN_BIN));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(not(target_os = "windows"))]
            candidates.push(dir.join("openvpn"));
            #[cfg(target_os = "windows")]
            {
                candidates.push(dir.join("openvpn").join("openvpn.exe"));
                candidates.push(dir.join("openvpn.exe"));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        candidates.push(std::path::PathBuf::from(
            "/Applications/BossVPN.app/Contents/Resources/bin/openvpn",
        ));
        candidates.push(std::path::PathBuf::from(DEFAULT_OPENVPN_BIN));
        candidates.push(std::path::PathBuf::from(
            "/usr/local/opt/openvpn/sbin/openvpn",
        ));
    }
    #[cfg(target_os = "windows")]
    {
        candidates.push(std::path::PathBuf::from(DEFAULT_OPENVPN_BIN));
        candidates.push(std::path::PathBuf::from(
            r"C:\Program Files (x86)\OpenVPN\bin\openvpn.exe",
        ));
    }
    candidates.into_iter().find(|p| p.exists())
}

pub use config::{
    expand_tilde, normalize_domain, normalize_path_prefix, save_config_atomic, AppConfig,
    ConfigError, EndpointVar, HostAlias, HostAliasMode, HttpRouteTarget, ProxyConfig,
    QuickLink, QuickLinkVisibility, RemoteOverride, ServiceRule, VpnConfig, VpnKind, VpnProfile,
    VpnRouteEntry,
};
pub use ipc::{
    DaemonEvent, DaemonStatus, DoctorCheck, DoctorReport, DoctorStatus, LogEntry, LogLevel,
    LogSource, RouteMode, RpcMethod, RpcRequest, RpcResponse, RuntimeSnapshot, SecretString,
};
pub use ovpn::{build_runtime_ovpn, parse_ovpn_summary, OvpnError, OvpnSummary};
pub use routes::{analyze_route_coverage, generate_flclash_rules, UncoveredTarget};
