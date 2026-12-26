use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::Local;
use ipnet::Ipv4Net;
use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

use crate::DEFAULT_KEYCHAIN_SERVICE;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub schema_version: u32,
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub endpoints: Vec<EndpointVar>,
    pub vpn: VpnConfig,
    #[serde(default)]
    pub services: Vec<ServiceRule>,
    #[serde(default)]
    pub host_aliases: Vec<HostAlias>,
    #[serde(default)]
    pub quick_links: Vec<QuickLink>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum QuickLinkVisibility {
    #[default]
    Always,
    VpnOnly,
    LocalOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuickLink {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub visibility: QuickLinkVisibility,
    pub local_url: String,
    #[serde(default)]
    pub vpn_url: Option<String>,
    #[serde(default = "default_quick_link_family")]
    pub family: String,
    #[serde(default = "default_quick_link_icon")]
    pub icon: String,
    #[serde(default)]
    pub note: String,
}

fn default_quick_link_family() -> String {
    "violet".to_string()
}

fn default_quick_link_icon() -> String {
    "arrow.up.right".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    #[serde(default = "default_http_listen")]
    pub http_listen: String,
    #[serde(default = "default_https_listen")]
    pub https_listen: String,
    #[serde(default = "default_true")]
    pub enable_local_tls: bool,
    #[serde(default = "default_vip_prefix")]
    pub vip_prefix: String,
}

fn default_http_listen() -> String {
    "127.0.0.1:80".to_string()
}

fn default_https_listen() -> String {
    "127.0.0.1:443".to_string()
}

fn default_true() -> bool {
    true
}

fn default_vip_prefix() -> String {
    "127.0.10".to_string()
}

fn default_connect_timeout() -> u64 {
    30
}

fn default_disconnect_timeout() -> u64 {
    15
}

fn default_keychain_service() -> String {
    DEFAULT_KEYCHAIN_SERVICE.to_string()
}

fn default_openvpn_binary() -> String {
    crate::DEFAULT_OPENVPN_BIN.to_string()
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            http_listen: default_http_listen(),
            https_listen: default_https_listen(),
            enable_local_tls: true,
            vip_prefix: default_vip_prefix(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EndpointVar {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VpnConfig {
    pub active_profile_id: String,
    #[serde(default = "default_connect_timeout")]
    pub connect_timeout_seconds: u64,
    #[serde(default = "default_disconnect_timeout")]
    pub disconnect_timeout_seconds: u64,
    #[serde(default)]
    pub profiles: Vec<VpnProfile>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum VpnKind {
    #[serde(rename = "openvpn-cli")]
    OpenVpnCli,
    #[serde(rename = "wireguard")]
    WireGuard,
    #[serde(rename = "easytier")]
    EasyTier,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteOverride {
    pub host: String,
    pub port: u16,
    #[serde(default = "default_udp")]
    pub proto: String,
}

fn default_udp() -> String {
    "udp".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VpnRouteEntry {
    pub cidr: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VpnProfile {
    pub id: String,
    pub name: String,
    pub kind: VpnKind,
    #[serde(default)]
    pub ovpn_path: String,
    #[serde(default)]
    pub username: String,
    #[serde(default = "default_keychain_service")]
    pub keychain_service: String,
    #[serde(default = "default_openvpn_binary")]
    pub openvpn_binary: String,
    #[serde(default)]
    pub remote_override: Option<RemoteOverride>,
    #[serde(default = "default_true")]
    pub keep_ovpn_routes: bool,
    #[serde(default)]
    pub custom_routes: Vec<VpnRouteEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceRule {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub domains: Vec<String>,
    #[serde(default)]
    pub tls_domains: Vec<String>,
    #[serde(default)]
    pub open_url: Option<String>,
    pub local: HttpRouteTarget,
    pub vpn: HttpRouteTarget,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HttpRouteTarget {
    pub upstream: String,
    #[serde(default)]
    pub path_prefix: String,
    #[serde(default)]
    pub override_host: Option<String>,
    #[serde(default)]
    pub strip_response_headers: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum HostAliasMode {
    DirectHosts,
    TcpProxy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostAlias {
    pub id: String,
    pub name: String,
    pub domain: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub mode: HostAliasMode,
    #[serde(default)]
    pub local_host: Option<String>,
    #[serde(default)]
    pub vpn_host: Option<String>,
    #[serde(default)]
    pub vip: Option<String>,
    #[serde(default)]
    pub listen_port: Option<u16>,
    #[serde(default)]
    pub local_target: Option<String>,
    #[serde(default)]
    pub vpn_target: Option<String>,
    #[serde(default)]
    pub note: String,
}

fn id_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").unwrap())
}

fn domain_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$").unwrap())
}

fn template_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\$\{([A-Za-z0-9][A-Za-z0-9._-]{0,63})\}").unwrap())
}

fn header_name_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9-]+$").unwrap())
}

fn host_header_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9.-]+(:[0-9]{1,5})?$").unwrap())
}

pub fn normalize_domain(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let no_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(&trimmed);
    no_scheme.trim_end_matches('/').to_string()
}

pub fn normalize_path_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return String::new();
    }
    let with_slash = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    let stripped = with_slash.trim_end_matches('/');
    if stripped.is_empty() {
        String::new()
    } else {
        stripped.to_string()
    }
}

pub fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

pub fn default_user_config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("BossVPN");
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile).join(".config").join("bossvpn");
        }
        return PathBuf::from(r"C:\ProgramData\BossVPN");
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("bossvpn");
        }
        PathBuf::from(".config/bossvpn")
    }
}

pub fn default_user_config_path() -> PathBuf {
    default_user_config_dir().join("config.json")
}

fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h == "::1" || h == "[::1]" {
        return true;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return ip.is_loopback();
    }
    false
}

fn parse_host_port(target: &str) -> Result<(String, u16), ConfigError> {
    let trimmed = target.trim();
    let (host, port_str) = trimmed
        .rsplit_once(':')
        .ok_or_else(|| ConfigError::Validation(format!("Invalid host:port target: {trimmed}")))?;
    if host.is_empty() || !domain_regex().is_match(&host.to_ascii_lowercase()) {
        return Err(ConfigError::Validation(format!(
            "Invalid target host '{host}' in '{trimmed}'"
        )));
    }
    let port: u16 = port_str
        .parse()
        .map_err(|_| ConfigError::Validation(format!("Invalid target port '{port_str}' in '{trimmed}'")))?;
    if port == 0 {
        return Err(ConfigError::Validation(format!(
            "Target port cannot be 0 in '{trimmed}'"
        )));
    }
    Ok((host.to_ascii_lowercase(), port))
}

impl AppConfig {
    pub fn company_default_template() -> Self {
        Self {
            schema_version: 2,
            proxy: ProxyConfig::default(),
            endpoints: vec![],
            vpn: VpnConfig {
                active_profile_id: "company-ovpn".into(),
                connect_timeout_seconds: 45,
                disconnect_timeout_seconds: 20,
                profiles: vec![VpnProfile {
                    id: "company-ovpn".into(),
                    name: "公司内网 (OpenVPN)".into(),
                    kind: VpnKind::OpenVpnCli,
                    ovpn_path: String::new(),
                    username: String::new(),
                    keychain_service: DEFAULT_KEYCHAIN_SERVICE.into(),
                    openvpn_binary: crate::DEFAULT_BUNDLED_OPENVPN_BIN.into(),
                    remote_override: None,
                    keep_ovpn_routes: true,
                    custom_routes: vec![],
                }],
            },
            services: vec![],
            host_aliases: vec![],
            quick_links: vec![],
        }
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path)?;
        let mut cfg: AppConfig = serde_json::from_str(&content)?;
        cfg.normalize();
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn normalize(&mut self) {
        for ep in &mut self.endpoints {
            ep.id = ep.id.trim().to_string();
            ep.host = ep.host.trim().to_ascii_lowercase();
        }
        for svc in &mut self.services {
            svc.domains = svc.domains.iter().map(|d| normalize_domain(d)).collect();
            svc.tls_domains = svc.tls_domains.iter().map(|d| normalize_domain(d)).collect();
            svc.local.path_prefix = normalize_path_prefix(&svc.local.path_prefix);
            svc.vpn.path_prefix = normalize_path_prefix(&svc.vpn.path_prefix);
            svc.local.upstream = svc.local.upstream.trim().trim_end_matches('/').to_string();
            svc.vpn.upstream = svc.vpn.upstream.trim().trim_end_matches('/').to_string();
            if let Some(ref mut h) = svc.local.override_host {
                let t = h.trim().to_string();
                if t.is_empty() {
                    svc.local.override_host = None;
                } else {
                    *h = t;
                }
            }
            if let Some(ref mut h) = svc.vpn.override_host {
                let t = h.trim().to_string();
                if t.is_empty() {
                    svc.vpn.override_host = None;
                } else {
                    *h = t;
                }
            }
        }
        for alias in &mut self.host_aliases {
            alias.domain = normalize_domain(&alias.domain);
            if let Some(ref mut h) = alias.local_host {
                *h = h.trim().to_string();
            }
            if let Some(ref mut h) = alias.vpn_host {
                *h = h.trim().to_string();
            }
            if let Some(ref mut v) = alias.vip {
                *v = v.trim().to_string();
            }
            if let Some(ref mut t) = alias.local_target {
                *t = t.trim().to_string();
            }
            if let Some(ref mut t) = alias.vpn_target {
                *t = t.trim().to_string();
            }
        }
        for link in &mut self.quick_links {
            link.id = link.id.trim().to_string();
            link.name = link.name.trim().to_string();
            link.local_url = link.local_url.trim().to_string();
            if let Some(ref mut v) = link.vpn_url {
                let t = v.trim().to_string();
                if t.is_empty() {
                    link.vpn_url = None;
                } else {
                    *v = t;
                }
            }
            link.family = link.family.trim().to_ascii_lowercase();
            if link.family.is_empty() {
                link.family = default_quick_link_family();
            }
            link.icon = link.icon.trim().to_string();
            if link.icon.is_empty() {
                link.icon = default_quick_link_icon();
            }
        }
    }

    pub fn endpoint_map(&self) -> HashMap<&str, &str> {
        self.endpoints
            .iter()
            .map(|e| (e.id.as_str(), e.host.as_str()))
            .collect()
    }

    pub fn expand_template(&self, input: &str) -> Result<String, ConfigError> {
        let map = self.endpoint_map();
        let mut missing = None;
        let result = template_regex().replace_all(input, |caps: &regex::Captures<'_>| {
            let key = &caps[1];
            match map.get(key) {
                Some(val) => (*val).to_string(),
                None => {
                    missing = Some(key.to_string());
                    caps[0].to_string()
                }
            }
        });
        if let Some(key) = missing {
            return Err(ConfigError::Validation(format!(
                "Unknown endpoint variable '${{{key}}}' in '{input}'"
            )));
        }
        if result.contains("${") {
            return Err(ConfigError::Validation(format!(
                "Malformed endpoint template in '{input}'"
            )));
        }
        Ok(result.into_owned())
    }

    pub fn endpoint_ids_referenced_in(&self, input: &str) -> Vec<String> {
        template_regex()
            .captures_iter(input)
            .map(|c| c[1].to_string())
            .collect()
    }

    pub fn active_profile(&self) -> Option<&VpnProfile> {
        self.vpn
            .profiles
            .iter()
            .find(|p| p.id == self.vpn.active_profile_id)
    }

    pub fn active_profile_mut(&mut self) -> Option<&mut VpnProfile> {
        let active = self.vpn.active_profile_id.clone();
        self.vpn.profiles.iter_mut().find(|p| p.id == active)
    }

    pub fn managed_domains_all(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        for svc in &self.services {
            for d in &svc.domains {
                set.insert(normalize_domain(d));
            }
        }
        for alias in &self.host_aliases {
            set.insert(normalize_domain(&alias.domain));
        }
        set
    }

    pub fn next_available_vip(&self) -> Option<String> {
        let used: HashSet<&str> = self
            .host_aliases
            .iter()
            .filter_map(|a| a.vip.as_deref())
            .collect();
        for octet in 1..=254u8 {
            let candidate = format!("{}.{}", self.proxy.vip_prefix, octet);
            if !used.contains(candidate.as_str()) {
                return Some(candidate);
            }
        }
        None
    }

    pub fn parse_vip_prefix(&self) -> Result<[u8; 3], ConfigError> {
        let parts: Vec<&str> = self.proxy.vip_prefix.split('.').collect();
        if parts.len() != 3 {
            return Err(ConfigError::Validation(format!(
                "Invalid vipPrefix '{}': expected 'a.b.c' such as '127.0.10'",
                self.proxy.vip_prefix
            )));
        }
        let a: u8 = parts[0]
            .parse()
            .map_err(|_| ConfigError::Validation("Invalid vipPrefix octet".into()))?;
        let b: u8 = parts[1]
            .parse()
            .map_err(|_| ConfigError::Validation("Invalid vipPrefix octet".into()))?;
        let c: u8 = parts[2]
            .parse()
            .map_err(|_| ConfigError::Validation("Invalid vipPrefix octet".into()))?;
        if a != 127 {
            return Err(ConfigError::Validation(format!(
                "vipPrefix '{}' must stay inside loopback 127.x.x",
                self.proxy.vip_prefix
            )));
        }
        Ok([a, b, c])
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != 2 {
            return Err(ConfigError::Validation(format!(
                "Unsupported schemaVersion {} (expected 2)",
                self.schema_version
            )));
        }

        // Validate proxy listen addresses
        self.proxy
            .http_listen
            .parse::<std::net::SocketAddr>()
            .map_err(|e| ConfigError::Validation(format!("Invalid proxy.httpListen: {e}")))?;
        self.proxy
            .https_listen
            .parse::<std::net::SocketAddr>()
            .map_err(|e| ConfigError::Validation(format!("Invalid proxy.httpsListen: {e}")))?;
        let vip_prefix = self.parse_vip_prefix()?;

        // Validate endpoints
        let mut endpoint_ids = HashSet::new();
        for ep in &self.endpoints {
            if !id_regex().is_match(&ep.id) {
                return Err(ConfigError::Validation(format!(
                    "Invalid endpoint id '{}'",
                    ep.id
                )));
            }
            if !endpoint_ids.insert(ep.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Duplicate endpoint id '{}'",
                    ep.id
                )));
            }
            if ep.host.is_empty() || !domain_regex().is_match(&ep.host) {
                return Err(ConfigError::Validation(format!(
                    "Invalid endpoint host '{}' for '{}'",
                    ep.host, ep.id
                )));
            }
            if is_loopback_host(&ep.host) {
                return Err(ConfigError::Validation(format!(
                    "Endpoint '{}' cannot point to loopback address '{}'",
                    ep.id, ep.host
                )));
            }
        }

        // Validate VPN profiles
        if self.vpn.connect_timeout_seconds == 0 || self.vpn.disconnect_timeout_seconds == 0 {
            return Err(ConfigError::Validation(
                "VPN timeouts must be greater than 0".into(),
            ));
        }
        let mut profile_ids = HashSet::new();
        for profile in &self.vpn.profiles {
            if !id_regex().is_match(&profile.id) {
                return Err(ConfigError::Validation(format!(
                    "Invalid profile id '{}'",
                    profile.id
                )));
            }
            if !profile_ids.insert(profile.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Duplicate profile id '{}'",
                    profile.id
                )));
            }
            if let Some(ref ov) = profile.remote_override {
                if !domain_regex().is_match(&ov.host.to_ascii_lowercase()) {
                    return Err(ConfigError::Validation(format!(
                        "Invalid remoteOverride.host '{}'",
                        ov.host
                    )));
                }
                if ov.port == 0 {
                    return Err(ConfigError::Validation(
                        "remoteOverride.port cannot be 0".into(),
                    ));
                }
                let proto = ov.proto.to_ascii_lowercase();
                if proto != "udp" && proto != "tcp" && proto != "tcp-client" && proto != "udp4" && proto != "tcp4" {
                    return Err(ConfigError::Validation(format!(
                        "Invalid remoteOverride.proto '{}' (expected udp or tcp)",
                        ov.proto
                    )));
                }
            }
            for r in &profile.custom_routes {
                r.cidr.parse::<Ipv4Net>().map_err(|e| {
                    ConfigError::Validation(format!(
                        "Invalid custom route CIDR '{}' in profile '{}': {e}",
                        r.cidr, profile.id
                    ))
                })?;
            }
        }
        if !self.vpn.profiles.is_empty() && !profile_ids.contains(self.vpn.active_profile_id.as_str())
        {
            return Err(ConfigError::Validation(format!(
                "activeProfileId '{}' does not exist in vpn.profiles",
                self.vpn.active_profile_id
            )));
        }

        // Collect all managed domains for anti-loop check and duplicate detection
        let mut seen_domains: HashMap<String, String> = HashMap::new();
        let mut service_ids = HashSet::new();
        for svc in &self.services {
            if !id_regex().is_match(&svc.id) {
                return Err(ConfigError::Validation(format!(
                    "Invalid service id '{}'",
                    svc.id
                )));
            }
            if !service_ids.insert(svc.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Duplicate service id '{}'",
                    svc.id
                )));
            }
            if svc.domains.is_empty() {
                return Err(ConfigError::Validation(format!(
                    "Service '{}' must declare at least one domain",
                    svc.id
                )));
            }
            let svc_domain_set: HashSet<&str> = svc.domains.iter().map(String::as_str).collect();
            for d in &svc.domains {
                if !domain_regex().is_match(d) {
                    return Err(ConfigError::Validation(format!(
                        "Invalid domain '{d}' in service '{}'",
                        svc.id
                    )));
                }
                if let Some(prev) = seen_domains.insert(d.clone(), format!("service:{}", svc.id)) {
                    return Err(ConfigError::Validation(format!(
                        "Duplicate domain '{d}' used by {prev} and service:{}",
                        svc.id
                    )));
                }
            }
            for td in &svc.tls_domains {
                if !svc_domain_set.contains(td.as_str()) {
                    return Err(ConfigError::Validation(format!(
                        "tlsDomain '{td}' must be included in domains of service '{}'",
                        svc.id
                    )));
                }
            }
        }

        let mut alias_ids = HashSet::new();
        for alias in &self.host_aliases {
            if !id_regex().is_match(&alias.id) {
                return Err(ConfigError::Validation(format!(
                    "Invalid hostAlias id '{}'",
                    alias.id
                )));
            }
            if !alias_ids.insert(alias.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Duplicate hostAlias id '{}'",
                    alias.id
                )));
            }
            if !domain_regex().is_match(&alias.domain) {
                return Err(ConfigError::Validation(format!(
                    "Invalid domain '{}' in hostAlias '{}'",
                    alias.domain, alias.id
                )));
            }
            if let Some(prev) =
                seen_domains.insert(alias.domain.clone(), format!("hostAlias:{}", alias.id))
            {
                return Err(ConfigError::Validation(format!(
                    "Duplicate domain '{}' used by {prev} and hostAlias:{}",
                    alias.domain, alias.id
                )));
            }
        }

        // Anti-loop check: endpoints cannot equal any managed domain
        for ep in &self.endpoints {
            if seen_domains.contains_key(&ep.host) {
                return Err(ConfigError::Validation(format!(
                    "Endpoint '{}' host '{}' conflicts with a managed BossVPN domain (loop prevention)",
                    ep.id, ep.host
                )));
            }
        }

        // Validate HTTP route targets
        for svc in &self.services {
            for (label, target) in [("local", &svc.local), ("vpn", &svc.vpn)] {
                let expanded = self.expand_template(&target.upstream)?;
                let parsed = Url::parse(&expanded).map_err(|e| {
                    ConfigError::Validation(format!(
                        "Invalid {label} upstream '{}' in service '{}': {e}",
                        expanded, svc.id
                    ))
                })?;
                if parsed.scheme() != "http" && parsed.scheme() != "https" {
                    return Err(ConfigError::Validation(format!(
                        "Service '{}' {label} upstream must use http or https scheme",
                        svc.id
                    )));
                }
                let host = parsed.host_str().ok_or_else(|| {
                    ConfigError::Validation(format!(
                        "Service '{}' {label} upstream missing host",
                        svc.id
                    ))
                })?;
                let host_lc = host.to_ascii_lowercase();
                if is_loopback_host(&host_lc) || seen_domains.contains_key(&host_lc) {
                    return Err(ConfigError::Validation(format!(
                        "Service '{}' {label} upstream host '{host_lc}' would cause a loopback/self-proxy loop",
                        svc.id
                    )));
                }
                if !target.path_prefix.is_empty() && !target.path_prefix.starts_with('/') {
                    return Err(ConfigError::Validation(format!(
                        "Invalid pathPrefix '{}' in service '{}'",
                        target.path_prefix, svc.id
                    )));
                }
                if let Some(ref oh) = target.override_host {
                    if !host_header_regex().is_match(oh) {
                        return Err(ConfigError::Validation(format!(
                            "Invalid overrideHost '{oh}' in service '{}'",
                            svc.id
                        )));
                    }
                }
                for h in &target.strip_response_headers {
                    if !header_name_regex().is_match(h) {
                        return Err(ConfigError::Validation(format!(
                            "Invalid stripResponseHeaders entry '{h}' in service '{}'",
                            svc.id
                        )));
                    }
                }
            }
        }

        // Validate host aliases
        let mut used_vip_ports: HashSet<(String, u16)> = HashSet::new();
        for alias in &self.host_aliases {
            match alias.mode {
                HostAliasMode::DirectHosts => {
                    let local_raw = alias.local_host.as_deref().ok_or_else(|| {
                        ConfigError::Validation(format!(
                            "DirectHosts alias '{}' requires localHost",
                            alias.id
                        ))
                    })?;
                    let vpn_raw = alias.vpn_host.as_deref().unwrap_or(local_raw);
                    for (label, raw) in [("localHost", local_raw), ("vpnHost", vpn_raw)] {
                        let expanded = self.expand_template(raw)?;
                        let host_lc = expanded.to_ascii_lowercase();
                        if !domain_regex().is_match(&host_lc) {
                            return Err(ConfigError::Validation(format!(
                                "Invalid {label} '{expanded}' in hostAlias '{}'",
                                alias.id
                            )));
                        }
                        if is_loopback_host(&host_lc) || seen_domains.contains_key(&host_lc) {
                            return Err(ConfigError::Validation(format!(
                                "hostAlias '{}' {label} '{host_lc}' would cause a loopback/self-reference loop",
                                alias.id
                            )));
                        }
                    }
                }
                HostAliasMode::TcpProxy => {
                    let vip_str = alias.vip.as_deref().ok_or_else(|| {
                        ConfigError::Validation(format!(
                            "TcpProxy alias '{}' requires vip",
                            alias.id
                        ))
                    })?;
                    let vip_ip: Ipv4Addr = vip_str.parse().map_err(|_| {
                        ConfigError::Validation(format!(
                            "Invalid vip '{vip_str}' in hostAlias '{}'",
                            alias.id
                        ))
                    })?;
                    let octets = vip_ip.octets();
                    if octets[0] != vip_prefix[0]
                        || octets[1] != vip_prefix[1]
                        || octets[2] != vip_prefix[2]
                        || octets[3] == 0
                        || octets[3] == 255
                    {
                        return Err(ConfigError::Validation(format!(
                            "VIP '{vip_str}' in hostAlias '{}' must be in {}.1..={}.254",
                            alias.id, self.proxy.vip_prefix, self.proxy.vip_prefix
                        )));
                    }
                    let port = alias.listen_port.ok_or_else(|| {
                        ConfigError::Validation(format!(
                            "TcpProxy alias '{}' requires listenPort",
                            alias.id
                        ))
                    })?;
                    if port == 0 {
                        return Err(ConfigError::Validation(format!(
                            "listenPort cannot be 0 in hostAlias '{}'",
                            alias.id
                        )));
                    }
                    if alias.enabled && !used_vip_ports.insert((vip_str.to_string(), port)) {
                        return Err(ConfigError::Validation(format!(
                            "Duplicate TcpProxy binding {vip_str}:{port} in hostAlias '{}'",
                            alias.id
                        )));
                    }
                    let local_raw = alias.local_target.as_deref().ok_or_else(|| {
                        ConfigError::Validation(format!(
                            "TcpProxy alias '{}' requires localTarget",
                            alias.id
                        ))
                    })?;
                    let vpn_raw = alias.vpn_target.as_deref().unwrap_or(local_raw);
                    for (label, raw) in [("localTarget", local_raw), ("vpnTarget", vpn_raw)] {
                        let expanded = self.expand_template(raw)?;
                        let (host, _) = parse_host_port(&expanded)?;
                        if is_loopback_host(&host) || seen_domains.contains_key(&host) {
                            return Err(ConfigError::Validation(format!(
                                "hostAlias '{}' {label} host '{host}' would cause a loopback/self-proxy loop",
                                alias.id
                            )));
                        }
                    }
                }
            }
        }

        // Validate quick links (no anti-loop check: browser links may point to managed or external domains)
        let mut quick_ids = HashSet::new();
        for link in &self.quick_links {
            if !id_regex().is_match(&link.id) {
                return Err(ConfigError::Validation(format!(
                    "Invalid quickLink id '{}'",
                    link.id
                )));
            }
            if !quick_ids.insert(link.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Duplicate quickLink id '{}'",
                    link.id
                )));
            }
            if link.name.trim().is_empty() {
                return Err(ConfigError::Validation(format!(
                    "quickLink '{}' requires a non-empty name",
                    link.id
                )));
            }
            if !matches!(
                link.family.as_str(),
                "teal" | "violet" | "plum" | "navy" | "amber"
            ) {
                return Err(ConfigError::Validation(format!(
                    "Invalid quickLink family '{}' in '{}'",
                    link.family, link.id
                )));
            }
            for (label, raw_url) in [
                ("localUrl", Some(link.local_url.as_str())),
                ("vpnUrl", link.vpn_url.as_deref()),
            ] {
                if let Some(raw) = raw_url {
                    let expanded = self.expand_template(raw)?;
                    let parsed = Url::parse(&expanded).map_err(|e| {
                        ConfigError::Validation(format!(
                            "Invalid {label} '{expanded}' in quickLink '{}': {e}",
                            link.id
                        ))
                    })?;
                    if parsed.scheme() != "http" && parsed.scheme() != "https" {
                        return Err(ConfigError::Validation(format!(
                            "quickLink '{}' {label} must use http or https scheme",
                            link.id
                        )));
                    }
                }
            }
        }

        Ok(())
    }

    pub fn resolved_http_upstream(&self, raw: &str) -> Result<String, ConfigError> {
        self.expand_template(raw)
    }

    pub fn resolved_host_or_target(&self, raw: &str) -> Result<String, ConfigError> {
        self.expand_template(raw)
    }
}

pub fn save_config_atomic(path: &Path, config: &AppConfig) -> Result<(), ConfigError> {
    let mut normalized = config.clone();
    normalized.normalize();
    normalized.validate()?;

    let parent = path
        .parent()
        .ok_or_else(|| ConfigError::Validation("Config path has no parent directory".into()))?;
    fs::create_dir_all(parent)?;

    if path.exists() {
        let backup_dir = parent.join("backups");
        fs::create_dir_all(&backup_dir)?;
        let ts = Local::now().format("%Y%m%d-%H%M%S");
        let backup_path = backup_dir.join(format!("config-{ts}.json"));
        let _ = fs::copy(path, backup_path);
    }

    let json = serde_json::to_string_pretty(&normalized)?;
    let tmp_path = parent.join(format!(".config.tmp.{}", std::process::id()));
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> AppConfig {
        AppConfig {
            schema_version: 2,
            proxy: ProxyConfig::default(),
            endpoints: vec![
                EndpointVar {
                    id: "vpn-gw".into(),
                    name: "VPN GW".into(),
                    host: "10.10.1.10".into(),
                    note: String::new(),
                },
                EndpointVar {
                    id: "office-gitlab".into(),
                    name: "GitLab".into(),
                    host: "10.10.2.10".into(),
                    note: String::new(),
                },
            ],
            vpn: VpnConfig {
                active_profile_id: "company".into(),
                connect_timeout_seconds: 30,
                disconnect_timeout_seconds: 15,
                profiles: vec![VpnProfile {
                    id: "company".into(),
                    name: "Company".into(),
                    kind: VpnKind::OpenVpnCli,
                    ovpn_path: "/tmp/test.ovpn".into(),
                    username: "user".into(),
                    keychain_service: DEFAULT_KEYCHAIN_SERVICE.into(),
                    openvpn_binary: crate::DEFAULT_OPENVPN_BIN.into(),
                    remote_override: None,
                    keep_ovpn_routes: true,
                    custom_routes: vec![],
                }],
            },
            services: vec![ServiceRule {
                id: "gitlab".into(),
                name: "GitLab".into(),
                enabled: true,
                domains: vec!["gitlab.example.internal".into(), "git.example.internal".into()],
                tls_domains: vec!["git.example.internal".into()],
                open_url: Some("http://gitlab.example.internal/".into()),
                local: HttpRouteTarget {
                    upstream: "http://${office-gitlab}:80".into(),
                    path_prefix: String::new(),
                    override_host: Some("gitlab.example.internal".into()),
                    strip_response_headers: vec!["Strict-Transport-Security".into()],
                },
                vpn: HttpRouteTarget {
                    upstream: "http://${vpn-gw}:8900".into(),
                    path_prefix: "/gitlab".into(),
                    override_host: None,
                    strip_response_headers: vec!["Strict-Transport-Security".into()],
                },
            }],
            host_aliases: vec![],
            quick_links: vec![],
        }
    }

    #[test]
    fn valid_config_expands_templates() {
        let cfg = sample_config();
        cfg.validate().unwrap();
        assert_eq!(
            cfg.expand_template("http://${vpn-gw}:8900").unwrap(),
            "http://10.10.1.10:8900"
        );
    }

    #[test]
    fn rejects_unknown_endpoint_template() {
        let mut cfg = sample_config();
        cfg.services[0].vpn.upstream = "http://${missing}:8900".into();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_loopback_upstream_and_self_domain() {
        let mut cfg = sample_config();
        cfg.services[0].local.upstream = "http://127.0.0.1:8080".into();
        assert!(cfg.validate().is_err());

        let mut cfg2 = sample_config();
        cfg2.services[0].local.upstream = "http://gitlab.example.internal:80".into();
        assert!(cfg2.validate().is_err());

        let mut cfg3 = sample_config();
        cfg3.endpoints[0].host = "git.example.internal".into();
        assert!(cfg3.validate().is_err());
    }

    #[test]
    fn rejects_duplicate_domains_across_service_and_alias() {
        let mut cfg = sample_config();
        cfg.host_aliases.push(HostAlias {
            id: "dup".into(),
            name: "Dup".into(),
            domain: "gitlab.example.internal".into(),
            enabled: true,
            mode: HostAliasMode::DirectHosts,
            local_host: Some("10.10.2.99".into()),
            vpn_host: None,
            vip: None,
            listen_port: None,
            local_target: None,
            vpn_target: None,
            note: String::new(),
        });
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn assigns_next_available_vip() {
        let mut cfg = sample_config();
        assert_eq!(cfg.next_available_vip(), Some("127.0.10.1".into()));
        cfg.host_aliases.push(HostAlias {
            id: "db1".into(),
            name: "DB1".into(),
            domain: "db1.company.local".into(),
            enabled: true,
            mode: HostAliasMode::TcpProxy,
            local_host: None,
            vpn_host: None,
            vip: Some("127.0.10.1".into()),
            listen_port: Some(3306),
            local_target: Some("10.10.2.30:3306".into()),
            vpn_target: Some("${vpn-gw}:13306".into()),
            note: String::new(),
        });
        cfg.validate().unwrap();
        assert_eq!(cfg.next_available_vip(), Some("127.0.10.2".into()));
    }

    #[test]
    fn normalizes_paths_and_domains() {
        assert_eq!(normalize_domain("HTTP://Git.Example.Internal/"), "git.example.internal");
        assert_eq!(normalize_path_prefix("gitlab/"), "/gitlab");
        assert_eq!(normalize_path_prefix("/"), "");
        assert_eq!(normalize_path_prefix("  "), "");
    }

    #[test]
    fn atomic_save_creates_backup_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let cfg = sample_config();
        save_config_atomic(&path, &cfg).unwrap();
        let loaded = AppConfig::load_from_path(&path).unwrap();
        assert_eq!(loaded, cfg);

        save_config_atomic(&path, &cfg).unwrap();
        assert!(dir.path().join("backups").exists());
    }

    #[test]
    fn company_default_template_is_valid_and_has_no_personal_credentials() {
        let cfg = AppConfig::company_default_template();
        cfg.validate().unwrap();
        assert!(cfg.endpoints.is_empty());
        assert!(cfg.services.is_empty());
        assert!(cfg.host_aliases.is_empty());
        assert!(cfg.quick_links.is_empty());
        let prof = cfg.active_profile().unwrap();
        assert!(prof.username.is_empty());
        assert!(prof.ovpn_path.is_empty());
        assert_eq!(prof.openvpn_binary, crate::DEFAULT_BUNDLED_OPENVPN_BIN);
    }

    #[test]
    fn resolve_openvpn_binary_prefers_configured_when_present() {
        let dir = tempfile::tempdir().unwrap();
        let fake_bin = dir.path().join("openvpn");
        fs::write(&fake_bin, "").unwrap();
        let resolved = crate::resolve_openvpn_binary(fake_bin.to_str().unwrap());
        assert_eq!(resolved, Some(fake_bin));
    }

    #[test]
    fn quick_links_backward_compat_and_validation() {
        let legacy_json = r#"{
            "schemaVersion": 2,
            "proxy": {"httpListen": "127.0.0.1:80", "httpsListen": "127.0.0.1:443"},
            "endpoints": [{"id": "vpn-gw", "name": "GW", "host": "10.10.1.10"}],
            "vpn": {"activeProfileId": "p1", "profiles": [{"id": "p1", "name": "P1", "kind": "openvpn-cli"}]},
            "services": []
        }"#;
        let mut cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert!(cfg.quick_links.is_empty());
        cfg.validate().unwrap();

        cfg.quick_links.push(QuickLink {
            id: "github".into(),
            name: "GitHub".into(),
            visibility: QuickLinkVisibility::LocalOnly,
            local_url: "https://github.com/".into(),
            vpn_url: None,
            family: "navy".into(),
            icon: "globe".into(),
            note: String::new(),
        });
        cfg.quick_links.push(QuickLink {
            id: "nacos".into(),
            name: "Nacos".into(),
            visibility: QuickLinkVisibility::VpnOnly,
            local_url: "http://${vpn-gw}:8848/nacos".into(),
            vpn_url: Some("http://${vpn-gw}:8848/nacos".into()),
            family: "teal".into(),
            icon: "server.rack".into(),
            note: String::new(),
        });
        cfg.validate().unwrap();

        cfg.quick_links[0].local_url = "ftp://example.com".into();
        assert!(cfg.validate().is_err());
    }
}
