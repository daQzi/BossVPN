use std::net::Ipv4Addr;
use std::process::Command;

use bossvpn_core::{
    analyze_route_coverage, AppConfig, DoctorCheck, DoctorReport, DoctorStatus, RouteMode,
};
use chrono::Local;
use ipnet::Ipv4Net;

use crate::hosts::HostsManager;
use crate::tls::{check_ca_trusted_in_system_store, LocalCaManager};

pub fn run_doctor(
    config: &AppConfig,
    ovpn_routes: &[Ipv4Net],
    http_listening: bool,
    https_listening: bool,
    hosts: &HostsManager,
    active_mode: RouteMode,
    ca: Option<&LocalCaManager>,
) -> DoctorReport {
    let mut checks = Vec::new();

    // 1. HTTP proxy listener
    checks.push(DoctorCheck {
        id: "proxy-http".into(),
        title: format!("HTTP 反代监听 ({})", config.proxy.http_listen),
        status: if http_listening {
            DoctorStatus::Pass
        } else {
            DoctorStatus::Fail
        },
        detail: if http_listening {
            "监听正常，无需 PF 端口转发".into()
        } else {
            "未监听，请检查 80 端口是否被 Caddy/Nginx 占用".into()
        },
        fix_hint: if http_listening {
            None
        } else {
            Some("停用旧版 Caddy 并重启 bossvpnd".into())
        },
    });

    // 2. HTTPS proxy listener
    if config.proxy.enable_local_tls {
        checks.push(DoctorCheck {
            id: "proxy-https".into(),
            title: format!("HTTPS 反代监听 ({})", config.proxy.https_listen),
            status: if https_listening {
                DoctorStatus::Pass
            } else {
                DoctorStatus::Fail
            },
            detail: if https_listening {
                "本地 TLS 监听正常".into()
            } else {
                "未监听，请检查 443 端口是否被占用".into()
            },
            fix_hint: if https_listening {
                None
            } else {
                Some("卸载旧版 PF anchor 并检查 443 端口占用".into())
            },
        });
    }

    // 3. Hosts synchronization
    if hosts.enabled {
        let synced = hosts.is_synced(config, active_mode);
        checks.push(DoctorCheck {
            id: "hosts-sync".into(),
            title: "/etc/hosts 受控区块同步".into(),
            status: if synced {
                DoctorStatus::Pass
            } else {
                DoctorStatus::Warn
            },
            detail: if synced {
                "所有启用的域名均已写入 # BEGIN BOSSVPN HOSTS".into()
            } else {
                "hosts 区块缺失或与当前配置不一致".into()
            },
            fix_hint: if synced {
                None
            } else {
                Some("在管理面板点击保存配置或重启 Daemon 触发同步".into())
            },
        });
    } else {
        checks.push(DoctorCheck {
            id: "hosts-sync".into(),
            title: "Hosts 同步 (测试模式跳过)".into(),
            status: DoctorStatus::Pass,
            detail: "当前运行在 --no-system-hosts 模式".into(),
            fix_hint: None,
        });
    }

    // 4. Local CA trust
    if config.proxy.enable_local_tls {
        let (status, detail, hint) = match ca {
            Some(c) if check_ca_trusted_in_system_store(&c.cert_path()) => (
                DoctorStatus::Pass,
                format!("BossVPN Local CA 已受系统信任 ({})", c.cert_path().display()),
                None,
            ),
            Some(c) => (
                DoctorStatus::Warn,
                format!("BossVPN Local CA 尚未在系统根证书库受信任 ({})", c.cert_path().display()),
                Some(if cfg!(target_os = "windows") {
                    format!("certutil -addstore -f Root \"{}\"", c.cert_path().display())
                } else {
                    format!(
                        "sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain \"{}\"",
                        c.cert_path().display()
                    )
                }),
            ),
            None => (
                DoctorStatus::Fail,
                "本地 CA 未初始化".into(),
                Some("检查 --ca-dir 权限".into()),
            ),
        };
        checks.push(DoctorCheck {
            id: "local-ca".into(),
            title: "本地根证书信任状态".into(),
            status,
            detail,
            fix_hint: hint,
        });
    }

    // 5. OpenVPN CLI binary
    if let Some(profile) = config.active_profile() {
        if let Some(bin) = bossvpn_core::resolve_openvpn_binary(&profile.openvpn_binary) {
            let ver = Command::new(&bin)
                .arg("--version")
                .output()
                .ok()
                .and_then(|o| {
                    let s = String::from_utf8_lossy(&o.stdout);
                    s.lines().next().map(String::from)
                })
                .unwrap_or_else(|| "可用".into());
            checks.push(DoctorCheck {
                id: "openvpn-bin".into(),
                title: "OpenVPN CLI 内核".into(),
                status: DoctorStatus::Pass,
                detail: format!("{ver} ({})", bin.display()),
                fix_hint: None,
            });
        } else {
            checks.push(DoctorCheck {
                id: "openvpn-bin".into(),
                title: "OpenVPN CLI 内核".into(),
                status: DoctorStatus::Fail,
                detail: format!("未找到可用 openvpn（配置路径: {}）", profile.openvpn_binary),
                fix_hint: Some("点击「安装/重装系统服务」或执行 brew install openvpn".into()),
            });
        }
    }

    // 6. Route coverage check
    let uncovered = analyze_route_coverage(config, ovpn_routes);
    if uncovered.is_empty() {
        checks.push(DoctorCheck {
            id: "route-coverage".into(),
            title: "VPN 分流网段覆盖".into(),
            status: DoctorStatus::Pass,
            detail: "所有配置的 VPN 内网 IP 均在分流网段内".into(),
            fix_hint: None,
        });
    } else {
        let list = uncovered
            .iter()
            .map(|u| format!("{} ({})", u.ip, u.source_label))
            .collect::<Vec<_>>()
            .join(", ");
        checks.push(DoctorCheck {
            id: "route-coverage".into(),
            title: "VPN 分流网段覆盖".into(),
            status: DoctorStatus::Warn,
            detail: format!("发现 {} 个未被分流网段覆盖的内网地址: {list}", uncovered.len()),
            fix_hint: Some("前往「VPN 分流网段」页一键补齐 /24 或 /32 路由".into()),
        });
    }

    // 7. FlClash / TUN route conflict check for configured endpoint IPv4s
    for ep in &config.endpoints {
        if let Ok(ip) = ep.host.parse::<Ipv4Addr>() {
            let iface = query_route_interface(ip);
            let status = match iface.as_deref() {
                Some(i) if i.starts_with("utun") => DoctorStatus::Warn,
                Some(_) => DoctorStatus::Pass,
                None => DoctorStatus::Warn,
            };
            let detail = match iface {
                Some(ref i) if i.starts_with("utun") => {
                    format!("{} ({}) 当前路由出口为 {i}（可能是 BossVPN 隧道或 FlClash TUN）", ep.name, ep.host)
                }
                Some(ref i) => format!("{} ({}) 当前路由出口为 {i}", ep.name, ep.host),
                None => format!("无法查询 {} ({}) 的路由出口", ep.name, ep.host),
            };
            checks.push(DoctorCheck {
                id: format!("route-ep-{}", ep.id),
                title: format!("节点路由出口: {}", ep.name),
                status,
                detail,
                fix_hint: if status == DoctorStatus::Warn {
                    Some("若未连接 BossVPN 却走 utun，请在 FlClash 中添加该 IP/32 为 DIRECT".into())
                } else {
                    None
                },
            });
        }
    }

    DoctorReport {
        generated_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        checks,
    }
}

fn query_route_interface(ip: Ipv4Addr) -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        let out = Command::new("/sbin/route")
            .args(["-n", "get", &ip.to_string()])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("interface:") {
                return Some(rest.trim().to_string());
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = format!(
            "(Find-NetRoute -RemoteIPAddress '{}' -ErrorAction SilentlyContinue | Select-Object -First 1).InterfaceAlias",
            ip
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
}
