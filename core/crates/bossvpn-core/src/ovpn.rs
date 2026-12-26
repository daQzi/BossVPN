use std::net::Ipv4Addr;

use ipnet::Ipv4Net;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::VpnProfile;

#[derive(Debug, Error)]
pub enum OvpnError {
    #[error("Invalid .ovpn directive: {0}")]
    InvalidDirective(String),
    #[error("Invalid CIDR route '{0}': {1}")]
    InvalidRoute(String, String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OvpnSummary {
    pub remotes: Vec<(String, u16)>,
    pub proto: String,
    pub cipher: Option<String>,
    pub data_ciphers: Option<String>,
    pub auth: Option<String>,
    pub route_nopull: bool,
    pub routes: Vec<String>,
    pub uses_auth_user_pass: bool,
    pub has_inline_ca: bool,
    pub has_inline_cert: bool,
    pub has_inline_key: bool,
    pub has_inline_tls_crypt: bool,
}

impl OvpnSummary {
    pub fn parsed_routes(&self) -> Vec<Ipv4Net> {
        self.routes
            .iter()
            .filter_map(|r| r.parse::<Ipv4Net>().ok())
            .collect()
    }
}

const DANGEROUS_DIRECTIVES: &[&str] = &[
    "up",
    "down",
    "route-up",
    "route-pre-down",
    "ipchange",
    "client-connect",
    "client-disconnect",
    "learn-address",
    "auth-user-pass-verify",
    "tls-verify",
    "script-security",
    "plugin",
    "management",
    "management-hold",
    "management-query-passwords",
    "management-client-user",
    "management-client-group",
    "management-log-cache",
    "management-forget-disconnect",
    "management-signal",
    "daemon",
    "writepid",
    "log",
    "log-append",
    "cd",
    "chroot",
    "user",
    "group",
];

fn netmask_to_prefix(mask: Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let ones = bits.leading_ones() as u8;
    let reconstructed = if ones == 0 {
        0u32
    } else {
        !0u32 << (32 - ones)
    };
    if bits == reconstructed {
        Some(ones)
    } else {
        None
    }
}

fn parse_route_directive(tokens: &[&str]) -> Option<Ipv4Net> {
    if tokens.len() < 2 {
        return None;
    }
    let ip_str = tokens[1];
    if ip_str.contains('/') {
        return ip_str.parse::<Ipv4Net>().ok();
    }
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let prefix = if tokens.len() >= 3 {
        if let Ok(mask) = tokens[2].parse::<Ipv4Addr>() {
            netmask_to_prefix(mask)?
        } else {
            // keyword such as vpn_gateway / net_gateway / default
            32
        }
    } else {
        32
    };
    Ipv4Net::new(ip, prefix).ok().map(|n| n.trunc())
}

pub fn parse_ovpn_summary(content: &str) -> OvpnSummary {
    let mut remotes = Vec::new();
    let mut proto = "udp".to_string();
    let mut cipher = None;
    let mut data_ciphers = None;
    let mut auth = None;
    let mut route_nopull = false;
    let mut routes = Vec::new();
    let mut uses_auth_user_pass = false;
    let mut has_inline_ca = false;
    let mut has_inline_cert = false;
    let mut has_inline_key = false;
    let mut has_inline_tls_crypt = false;

    let mut in_block: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(ref tag) = in_block {
            if line.eq_ignore_ascii_case(&format!("</{tag}>")) {
                in_block = None;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('<') && line.ends_with('>') && !line.starts_with("</") {
            let tag = line[1..line.len() - 1].trim().to_ascii_lowercase();
            match tag.as_str() {
                "ca" => has_inline_ca = true,
                "cert" => has_inline_cert = true,
                "key" => has_inline_key = true,
                "tls-crypt" | "tls-crypt-v2" | "tls-auth" => has_inline_tls_crypt = true,
                _ => {}
            }
            in_block = Some(tag);
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let directive = tokens[0].to_ascii_lowercase();
        match directive.as_str() {
            "remote" if tokens.len() >= 2 => {
                let host = tokens[1].to_string();
                let port: u16 = tokens
                    .get(2)
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(1194);
                remotes.push((host, port));
            }
            "proto" if tokens.len() >= 2 => {
                proto = tokens[1].to_ascii_lowercase();
            }
            "cipher" if tokens.len() >= 2 => {
                cipher = Some(tokens[1].to_string());
            }
            "data-ciphers" if tokens.len() >= 2 => {
                data_ciphers = Some(tokens[1].to_string());
            }
            "auth" if tokens.len() >= 2 => {
                auth = Some(tokens[1].to_string());
            }
            "route-nopull" => {
                route_nopull = true;
            }
            "auth-user-pass" => {
                uses_auth_user_pass = true;
            }
            "route" => {
                if let Some(net) = parse_route_directive(&tokens) {
                    let s = net.to_string();
                    if !routes.contains(&s) {
                        routes.push(s);
                    }
                }
            }
            _ => {}
        }
    }

    OvpnSummary {
        remotes,
        proto,
        cipher,
        data_ciphers,
        auth,
        route_nopull,
        routes,
        uses_auth_user_pass,
        has_inline_ca,
        has_inline_cert,
        has_inline_key,
        has_inline_tls_crypt,
    }
}

pub fn build_runtime_ovpn(source_content: &str, profile: &VpnProfile) -> Result<String, OvpnError> {
    let summary = parse_ovpn_summary(source_content);
    let mut output = String::with_capacity(source_content.len() + 512);
    output.push_str("# Generated by BossVPN runtime sanitizer - do not edit\n");

    let mut in_block: Option<String> = None;
    let mut has_route_nopull = false;
    let mut has_auth_user_pass = false;
    let mut has_data_ciphers = false;
    let mut has_data_ciphers_fallback = false;
    let mut has_auth_nocache = false;
    #[cfg(target_os = "windows")]
    let mut has_windows_driver = false;

    for raw_line in source_content.lines() {
        let trimmed = raw_line.trim();
        if let Some(ref tag) = in_block {
            output.push_str(raw_line);
            output.push('\n');
            if trimmed.eq_ignore_ascii_case(&format!("</{tag}>")) {
                in_block = None;
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('<') && trimmed.ends_with('>') && !trimmed.starts_with("</") {
            let tag = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            in_block = Some(tag);
            output.push_str(raw_line);
            output.push('\n');
            continue;
        }

        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let directive = tokens[0].to_ascii_lowercase();

        if DANGEROUS_DIRECTIVES.contains(&directive.as_str()) {
            continue;
        }

        if profile.remote_override.is_some() && (directive == "remote" || directive == "proto") {
            continue;
        }

        if !profile.keep_ovpn_routes && directive == "route" {
            continue;
        }

        match directive.as_str() {
            "route-nopull" => has_route_nopull = true,
            "auth-user-pass" => {
                has_auth_user_pass = true;
                // Always strip any external credentials file path; BossVPN supplies credentials via management socket.
                output.push_str("auth-user-pass\n");
                continue;
            }
            "data-ciphers" => has_data_ciphers = true,
            "data-ciphers-fallback" => has_data_ciphers_fallback = true,
            "auth-nocache" => has_auth_nocache = true,
            #[cfg(target_os = "windows")]
            "windows-driver" => has_windows_driver = true,
            _ => {}
        }

        output.push_str(trimmed);
        output.push('\n');
    }

    if let Some(ref ov) = profile.remote_override {
        let proto = ov.proto.to_ascii_lowercase();
        let proto_val = if proto == "tcp" {
            "tcp-client"
        } else {
            proto.as_str()
        };
        output.push_str(&format!("proto {proto_val}\n"));
        output.push_str(&format!("remote {} {}\n", ov.host.trim(), ov.port));
    }

    if !has_route_nopull {
        output.push_str("route-nopull\n");
    }

    if !has_auth_nocache {
        output.push_str("auth-nocache\n");
    }

    #[cfg(target_os = "windows")]
    if !has_windows_driver {
        output.push_str("windows-driver wintun\n");
    }

    // OpenVPN 2.6 / 2.7 compatibility: ensure legacy `cipher` (e.g. AES-256-CBC) is negotiated smoothly.
    if let Some(ref cipher) = summary.cipher {
        if !has_data_ciphers {
            let mut list = vec!["AES-256-GCM", "AES-128-GCM", "CHACHA20-POLY1305"];
            if !list.iter().any(|c| c.eq_ignore_ascii_case(cipher)) {
                list.push(cipher.as_str());
            }
            output.push_str(&format!("data-ciphers {}\n", list.join(":")));
        }
        if !has_data_ciphers_fallback {
            output.push_str(&format!("data-ciphers-fallback {cipher}\n"));
        }
    }

    if summary.uses_auth_user_pass && !has_auth_user_pass {
        output.push_str("auth-user-pass\n");
    }

    for entry in &profile.custom_routes {
        if !entry.enabled {
            continue;
        }
        let net: Ipv4Net = entry
            .cidr
            .parse()
            .map_err(|e: ipnet::AddrParseError| OvpnError::InvalidRoute(entry.cidr.clone(), e.to_string()))?;
        let truncated = net.trunc();
        output.push_str(&format!(
            "route {} {} vpn_gateway\n",
            truncated.network(),
            truncated.netmask()
        ));
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{RemoteOverride, VpnKind, VpnRouteEntry};

    const SAMPLE_OVPN: &str = r#"
client
dev tun
proto udp
remote 203.0.113.10 19797
auth SHA512
cipher AES-256-CBC
auth-user-pass /tmp/secret.txt
script-security 2
up /tmp/evil.sh
management 127.0.0.1 9999
route-nopull
route 10.10.1.0 255.255.255.0 vpn_gateway
route 10.10.2.0 255.255.255.0 vpn_gateway
<ca>
up /do-not-strip-inside-pem
-----BEGIN CERTIFICATE-----
FAKE
-----END CERTIFICATE-----
</ca>
<tls-crypt>
-----BEGIN OpenVPN Static key V1-----
FAKE
-----END OpenVPN Static key V1-----
</tls-crypt>
"#;

    fn test_profile() -> VpnProfile {
        VpnProfile {
            id: "test".into(),
            name: "Test".into(),
            kind: VpnKind::OpenVpnCli,
            ovpn_path: "/tmp/t.ovpn".into(),
            username: "wang".into(),
            keychain_service: crate::DEFAULT_KEYCHAIN_SERVICE.into(),
            openvpn_binary: crate::DEFAULT_OPENVPN_BIN.into(),
            remote_override: Some(RemoteOverride {
                host: "vpn.example.com".into(),
                port: 1194,
                proto: "tcp".into(),
            }),
            keep_ovpn_routes: true,
            custom_routes: vec![VpnRouteEntry {
                cidr: "10.10.88.0/24".into(),
                note: "new env".into(),
                enabled: true,
            }],
        }
    }

    #[test]
    fn parses_ovpn_summary_correctly() {
        let summary = parse_ovpn_summary(SAMPLE_OVPN);
        assert_eq!(summary.remotes, vec![("203.0.113.10".into(), 19797)]);
        assert_eq!(summary.proto, "udp");
        assert_eq!(summary.cipher.as_deref(), Some("AES-256-CBC"));
        assert_eq!(summary.auth.as_deref(), Some("SHA512"));
        assert!(summary.route_nopull);
        assert!(summary.uses_auth_user_pass);
        assert!(summary.has_inline_ca);
        assert!(summary.has_inline_tls_crypt);
        assert_eq!(
            summary.routes,
            vec!["10.10.1.0/24", "10.10.2.0/24"]
        );
    }

    #[test]
    fn sanitizes_dangerous_directives_and_adds_cipher_fallback() {
        let profile = test_profile();
        let runtime = build_runtime_ovpn(SAMPLE_OVPN, &profile).unwrap();

        assert!(!runtime.contains("\nup /tmp/evil.sh"));
        assert!(!runtime.contains("script-security"));
        assert!(!runtime.contains("management 127.0.0.1"));
        assert!(!runtime.contains("/tmp/secret.txt"));
        assert!(runtime.contains("auth-user-pass\n"));
        assert!(runtime.contains("auth-nocache\n"));
        assert!(runtime.contains("up /do-not-strip-inside-pem"));
        assert!(runtime.contains("proto tcp-client\n"));
        assert!(runtime.contains("remote vpn.example.com 1194\n"));
        assert!(runtime.contains("data-ciphers AES-256-GCM:AES-128-GCM:CHACHA20-POLY1305:AES-256-CBC\n"));
        assert!(runtime.contains("data-ciphers-fallback AES-256-CBC\n"));
        assert!(runtime.contains("route 10.10.88.0 255.255.255.0 vpn_gateway\n"));
        assert!(runtime.contains("route 10.10.1.0 255.255.255.0 vpn_gateway\n"));
    }

    #[test]
    fn drops_ovpn_routes_when_disabled() {
        let mut profile = test_profile();
        profile.keep_ovpn_routes = false;
        let runtime = build_runtime_ovpn(SAMPLE_OVPN, &profile).unwrap();
        assert!(!runtime.contains("route 10.10.1.0"));
        assert!(runtime.contains("route 10.10.88.0 255.255.255.0 vpn_gateway\n"));
    }
}
