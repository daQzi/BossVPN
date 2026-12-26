use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use ipnet::Ipv4Net;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::config::{AppConfig, HostAliasMode};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UncoveredTarget {
    pub ip: String,
    pub source_label: String,
    pub suggested_cidr_24: String,
    pub suggested_cidr_32: String,
}

pub fn is_private_internal_ipv4(ip: Ipv4Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
        return false;
    }
    let o = ip.octets();
    // RFC1918 + RFC6598 CGNAT
    o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 100 && (64..=127).contains(&o[1]))
}

pub fn effective_vpn_routes(config: &AppConfig, ovpn_routes: &[Ipv4Net]) -> Vec<Ipv4Net> {
    let mut set = BTreeSet::new();
    if let Some(profile) = config.active_profile() {
        if profile.keep_ovpn_routes {
            for net in ovpn_routes {
                set.insert(net.trunc());
            }
        }
        for entry in &profile.custom_routes {
            if entry.enabled {
                if let Ok(net) = entry.cidr.parse::<Ipv4Net>() {
                    set.insert(net.trunc());
                }
            }
        }
    } else {
        for net in ovpn_routes {
            set.insert(net.trunc());
        }
    }
    set.into_iter().collect()
}

fn extract_ipv4_from_host_port(raw: &str) -> Option<Ipv4Addr> {
    let trimmed = raw.trim();
    if let Ok(ip) = trimmed.parse::<Ipv4Addr>() {
        return Some(ip);
    }
    let host = trimmed.rsplit_once(':').map(|(h, _)| h).unwrap_or(trimmed);
    host.parse::<Ipv4Addr>().ok()
}

fn extract_ipv4_from_url(raw: &str) -> Option<Ipv4Addr> {
    let parsed = Url::parse(raw).ok()?;
    let host = parsed.host_str()?;
    host.parse::<Ipv4Addr>().ok()
}

pub fn analyze_route_coverage(config: &AppConfig, ovpn_routes: &[Ipv4Net]) -> Vec<UncoveredTarget> {
    let effective = effective_vpn_routes(config, ovpn_routes);
    let mut seen: BTreeSet<(Ipv4Addr, String)> = BTreeSet::new();
    let mut targets: Vec<(Ipv4Addr, String)> = Vec::new();

    for svc in &config.services {
        if !svc.enabled {
            continue;
        }
        if let Ok(expanded) = config.expand_template(&svc.vpn.upstream) {
            if let Some(ip) = extract_ipv4_from_url(&expanded) {
                let label = format!("服务:{} (VPN)", svc.name);
                if seen.insert((ip, label.clone())) {
                    targets.push((ip, label));
                }
            }
        }
    }

    for alias in &config.host_aliases {
        if !alias.enabled {
            continue;
        }
        match alias.mode {
            HostAliasMode::DirectHosts => {
                if let Some(raw) = alias.vpn_host.as_deref().or(alias.local_host.as_deref()) {
                    if let Ok(expanded) = config.expand_template(raw) {
                        if let Some(ip) = extract_ipv4_from_host_port(&expanded) {
                            let label = format!("主机:{} ({})", alias.name, alias.domain);
                            if seen.insert((ip, label.clone())) {
                                targets.push((ip, label));
                            }
                        }
                    }
                }
            }
            HostAliasMode::TcpProxy => {
                if let Some(raw) = alias.vpn_target.as_deref().or(alias.local_target.as_deref()) {
                    if let Ok(expanded) = config.expand_template(raw) {
                        if let Some(ip) = extract_ipv4_from_host_port(&expanded) {
                            let label = format!("TCP:{} ({})", alias.name, alias.domain);
                            if seen.insert((ip, label.clone())) {
                                targets.push((ip, label));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut uncovered = Vec::new();
    for (ip, source_label) in targets {
        if !is_private_internal_ipv4(ip) {
            continue;
        }
        let covered = effective.iter().any(|net| net.contains(&ip));
        if !covered {
            let o = ip.octets();
            uncovered.push(UncoveredTarget {
                ip: ip.to_string(),
                source_label,
                suggested_cidr_24: format!("{}.{}.{}.0/24", o[0], o[1], o[2]),
                suggested_cidr_32: format!("{ip}/32"),
            });
        }
    }

    uncovered
}

pub fn generate_flclash_rules(config: &AppConfig, ovpn_routes: &[Ipv4Net]) -> String {
    let mut cidrs = BTreeSet::new();
    for net in effective_vpn_routes(config, ovpn_routes) {
        cidrs.insert(net.to_string());
    }
    for ep in &config.endpoints {
        if let Ok(ip) = ep.host.parse::<Ipv4Addr>() {
            if is_private_internal_ipv4(ip) {
                cidrs.insert(format!("{ip}/32"));
            }
        }
    }
    for svc in &config.services {
        if !svc.enabled {
            continue;
        }
        for raw in [&svc.local.upstream, &svc.vpn.upstream] {
            if let Ok(expanded) = config.expand_template(raw) {
                if let Some(ip) = extract_ipv4_from_url(&expanded) {
                    if is_private_internal_ipv4(ip) {
                        cidrs.insert(format!("{ip}/32"));
                    }
                }
            }
        }
    }

    let mut domains = BTreeSet::new();
    for svc in &config.services {
        if svc.enabled {
            for d in &svc.domains {
                domains.insert(d.clone());
            }
        }
    }
    for alias in &config.host_aliases {
        if alias.enabled {
            domains.insert(alias.domain.clone());
        }
    }

    let mut out = String::new();
    out.push_str("# BossVPN — FlClash / Mihomo 直连规则片段\n");
    out.push_str("# 将以下规则添加到 FlClash 的 prepend-rules / rules 顶部，避免 TUN 抢走公司流量。\n");
    out.push_str("# 若开启 FlClash TUN + fake-ip，还需同时配置：\n");
    out.push_str("#   dns.fake-ip-filter: [\"+.example.internal\"] 且 dns.use-system-hosts: true\n");
    out.push_str("#   tun.route-exclude-address: [\"10.10.0.0/16\", \"10.8.0.0/24\"]\n");
    out.push_str("rules:\n");
    for d in domains {
        out.push_str(&format!("  - DOMAIN,{d},DIRECT\n"));
    }
    for c in cidrs {
        out.push_str(&format!("  - IP-CIDR,{c},DIRECT,no-resolve\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        EndpointVar, HostAlias, HttpRouteTarget, ProxyConfig, ServiceRule, VpnConfig, VpnKind,
        VpnProfile, VpnRouteEntry,
    };

    #[test]
    fn detects_uncovered_internal_ip_and_suggests_cidrs() {
        let cfg = AppConfig {
            schema_version: 2,
            proxy: ProxyConfig::default(),
            endpoints: vec![EndpointVar {
                id: "vpn-gw".into(),
                name: "GW".into(),
                host: "10.10.1.10".into(),
                note: String::new(),
            }],
            vpn: VpnConfig {
                active_profile_id: "p1".into(),
                connect_timeout_seconds: 30,
                disconnect_timeout_seconds: 15,
                profiles: vec![VpnProfile {
                    id: "p1".into(),
                    name: "P1".into(),
                    kind: VpnKind::OpenVpnCli,
                    ovpn_path: String::new(),
                    username: String::new(),
                    keychain_service: crate::DEFAULT_KEYCHAIN_SERVICE.into(),
                    openvpn_binary: crate::DEFAULT_OPENVPN_BIN.into(),
                    remote_override: None,
                    keep_ovpn_routes: true,
                    custom_routes: vec![VpnRouteEntry {
                        cidr: "10.10.99.0/24".into(),
                        note: String::new(),
                        enabled: true,
                    }],
                }],
            },
            services: vec![ServiceRule {
                id: "git".into(),
                name: "GitLab".into(),
                enabled: true,
                domains: vec!["gitlab.example.internal".into()],
                tls_domains: vec![],
                open_url: None,
                local: HttpRouteTarget {
                    upstream: "http://10.10.2.10:80".into(),
                    path_prefix: String::new(),
                    override_host: None,
                    strip_response_headers: vec![],
                },
                vpn: HttpRouteTarget {
                    upstream: "http://${vpn-gw}:8900".into(),
                    path_prefix: "/gitlab".into(),
                    override_host: None,
                    strip_response_headers: vec![],
                },
            }],
            host_aliases: vec![HostAlias {
                id: "new-db".into(),
                name: "新测试库".into(),
                domain: "newdb.company.local".into(),
                enabled: true,
                mode: HostAliasMode::DirectHosts,
                local_host: Some("10.10.88.20".into()),
                vpn_host: Some("10.10.88.20".into()),
                vip: None,
                listen_port: None,
                local_target: None,
                vpn_target: None,
                note: String::new(),
            }],
            quick_links: vec![],
        };

        let ovpn_routes = vec!["10.10.1.0/24".parse().unwrap()];
        let uncovered = analyze_route_coverage(&cfg, &ovpn_routes);
        assert_eq!(uncovered.len(), 1);
        assert_eq!(uncovered[0].ip, "10.10.88.20");
        assert_eq!(uncovered[0].suggested_cidr_24, "10.10.88.0/24");
        assert_eq!(uncovered[0].suggested_cidr_32, "10.10.88.20/32");

        let rules = generate_flclash_rules(&cfg, &ovpn_routes);
        assert!(rules.contains("DOMAIN,gitlab.example.internal,DIRECT"));
        assert!(rules.contains("DOMAIN,newdb.company.local,DIRECT"));
        assert!(rules.contains("IP-CIDR,10.10.1.0/24,DIRECT,no-resolve"));
        assert!(rules.contains("IP-CIDR,10.10.99.0/24,DIRECT,no-resolve"));
    }
}
