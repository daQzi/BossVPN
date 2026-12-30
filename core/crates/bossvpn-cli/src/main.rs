mod installer;
mod migrate;

use std::path::PathBuf;
#[cfg(not(target_os = "windows"))]
use std::process::Command;

use anyhow::{Context, Result};
use bossvpn_core::{
    AppConfig, DoctorReport, DoctorStatus, HostAlias, HostAliasMode, LogEntry, RpcMethod,
    RpcRequest, RpcResponse, RuntimeSnapshot, SecretString, DEFAULT_KEYCHAIN_SERVICE,
    DEFAULT_SOCKET_PATH,
};
use clap::{Parser, Subcommand};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Debug, Parser)]
#[command(name = "bossvpn", about = "BossVPN CLI & installer")]
struct Cli {
    #[arg(long, default_value = DEFAULT_SOCKET_PATH, global = true)]
    socket: PathBuf,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// 查看当前连接状态
    Status,
    /// 安装已由管理员确认来源的 FRP 客户端（需要管理员权限）
    #[cfg(target_os = "macos")]
    InstallFrp { directory: PathBuf },
    /// 连接公司 VPN
    On {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        save_keychain: bool,
    },
    /// 断开公司 VPN 并切回本地线路
    Off,
    /// 运行系统诊断
    Doctor,
    /// 输出 FlClash / Mihomo 直连规则 YAML
    FlclashRules,
    /// 查看最近日志
    Logs {
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// 管理公共节点变量 (endpoints)
    Endpoints {
        #[command(subcommand)]
        action: EndpointAction,
    },
    /// 查看 HTTP/HTTPS 服务路由
    Services {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// 管理内网主机域名 (/etc/hosts 与 TCP 转发)
    Hosts {
        #[command(subcommand)]
        action: HostAction,
    },
    /// 管理 VPN 动态分流网段
    VpnRoutes {
        #[command(subcommand)]
        action: RouteAction,
    },
    /// 从旧版 company-network 无损迁移配置到 ~/.config/bossvpn/
    MigrateLegacy {
        #[arg(long)]
        legacy_dir: Option<PathBuf>,
        #[arg(long)]
        ovpn: Option<PathBuf>,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// 生成不含个人凭据的公司默认配置模板（适合新同事首次初始化）
    InitDefault {
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
    /// 安装系统守护进程/Windows 服务 (需要管理员权限)
    InstallDaemon {
        #[arg(long)]
        user: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        binary: Option<PathBuf>,
    },
    /// 卸载系统 LaunchDaemon (需要 sudo)
    UninstallDaemon,
}

#[derive(Debug, Subcommand)]
enum EndpointAction {
    List,
    Set {
        id: String,
        host: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum ServiceAction {
    List,
}

#[derive(Debug, Subcommand)]
enum HostAction {
    List,
    Add {
        domain: String,
        #[arg(long)]
        local: String,
        #[arg(long)]
        vpn: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    Remove {
        domain: String,
    },
}

#[derive(Debug, Subcommand)]
enum RouteAction {
    List,
    Add {
        cidr: String,
        #[arg(long)]
        note: Option<String>,
    },
    Remove {
        cidr: String,
    },
}

async fn call_rpc(socket_path: &PathBuf, method: RpcMethod) -> Result<serde_json::Value> {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(socket_path)
        .await
        .with_context(|| format!("无法连接 BossVPN 守护进程 ({})", socket_path.display()))?;

    #[cfg(windows)]
    let stream = {
        use tokio::net::windows::named_pipe::ClientOptions;
        let path_str = socket_path.to_string_lossy().to_string();
        let mut attempt = 0;
        loop {
            match ClientOptions::new().open(&path_str) {
                Ok(c) => break c,
                Err(e) if attempt < 10 => {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    let _ = e;
                }
                Err(e) => {
                    return Err(anyhow::anyhow!(
                        "无法连接 BossVPN Windows 服务 ({path_str}): {e}"
                    ));
                }
            }
        }
    };

    let (read_half, mut write_half) = tokio::io::split(stream);
    let req = RpcRequest { id: 1, method };
    let mut payload = serde_json::to_vec(&req)?;
    payload.push(b'\n');
    write_half.write_all(&payload).await?;
    write_half.flush().await?;

    let mut line = String::new();
    let mut reader = BufReader::new(read_half);
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        anyhow::bail!("守护进程提前关闭了连接");
    }
    let resp: RpcResponse = serde_json::from_str(&line)?;
    if !resp.ok {
        anyhow::bail!("{}", resp.error.unwrap_or_else(|| "未知 RPC 错误".into()));
    }
    Ok(resp.result.unwrap_or(serde_json::Value::Null))
}

#[cfg(not(target_os = "windows"))]
fn read_keychain_password(service: &str, account: &str) -> Option<String> {
    let out = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn save_keychain_password(service: &str, account: &str, password: &str) -> Result<()> {
    let hex: String = password.bytes().map(|b| format!("{b:02x}")).collect();
    let status = Command::new("/usr/bin/security")
        .args(["add-generic-password", "-U", "-s", service, "-a", account, "-X", &hex])
        .status()
        .context("run security add-generic-password")?;
    if !status.success() {
        anyhow::bail!("写入 macOS Keychain 失败: {status}");
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn read_keychain_password(service: &str, account: &str) -> Option<String> {
    use windows_sys::Win32::Security::Credentials::{
        CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
    };
    let target = to_wide(&format!("BossVPN:{service}:{account}"));
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 || ptr.is_null() {
            return None;
        }
        let cred = &*ptr;
        let bytes = std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
        let result = String::from_utf8(bytes.to_vec()).ok();
        CredFree(ptr as *const _);
        result
    }
}

#[cfg(target_os = "windows")]
fn save_keychain_password(service: &str, account: &str, password: &str) -> Result<()> {
    use windows_sys::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };
    let mut target = to_wide(&format!("BossVPN:{service}:{account}"));
    let mut user = to_wide(account);
    let blob = password.as_bytes();
    let cred = CREDENTIALW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        Comment: std::ptr::null_mut(),
        LastWritten: unsafe { std::mem::zeroed() },
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: std::ptr::null_mut(),
        UserName: user.as_mut_ptr(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        anyhow::bail!("写入 Windows 凭据管理器失败");
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::MigrateLegacy {
            legacy_dir,
            ovpn,
            output,
        } => {
            let (cfg_path, ovpn_path) = migrate::migrate_legacy(legacy_dir, ovpn, output)?;
            println!("迁移完成！");
            println!("新配置文件: {}", cfg_path.display());
            if let Some(p) = ovpn_path {
                println!("已复制 .ovpn: {}", p.display());
            }
            println!("旧目录 ~/.config/company-network/ 未做任何修改。");
        }
        Commands::InitDefault { output, force } => {
            let out_path = output.unwrap_or_else(bossvpn_core::config::default_user_config_path);
            if out_path.exists() && !force {
                anyhow::bail!(
                    "配置文件已存在: {}（如需覆盖请加 --force）",
                    out_path.display()
                );
            }
            let template = AppConfig::company_default_template();
            bossvpn_core::save_config_atomic(&out_path, &template)?;
            println!("已生成默认公司模板配置: {}", out_path.display());
        }
        Commands::InstallDaemon {
            user,
            config,
            binary,
        } => {
            installer::install_daemon(user, config, binary)?;
        }
        Commands::UninstallDaemon => {
            installer::uninstall_daemon()?;
        }
        #[cfg(target_os = "macos")]
        Commands::InstallFrp { directory } => installer::install_frp(&directory)?,
        Commands::Status => {
            let val = call_rpc(&cli.socket, RpcMethod::GetState).await?;
            let snap: RuntimeSnapshot = serde_json::from_value(val)?;
            println!("status={:?}", snap.status);
            if snap.frp_active == Some(true) {
                println!("tunnel=frp");
            }
            println!("route={:?}", snap.active_route);
            println!("tunnel_ip={}", snap.tunnel_ip.as_deref().unwrap_or("-"));
            println!("utun={}", snap.utun_interface.as_deref().unwrap_or("-"));
            println!(
                "proxy=http:{} https:{} tcp_listeners:{}",
                snap.proxy_http_listening, snap.proxy_https_listening, snap.tcp_listeners
            );
            println!("hosts_synced={}", snap.hosts_synced);
            if !snap.uncovered_targets.is_empty() {
                println!("uncovered_targets={}", snap.uncovered_targets.len());
                for u in &snap.uncovered_targets {
                    println!("  ! {} ({}) 建议加入 {}", u.ip, u.source_label, u.suggested_cidr_24);
                }
            }
            if let Some(err) = snap.last_error {
                println!("last_error={err}");
            }
        }
        Commands::On {
            profile,
            username,
            save_keychain,
        } => {
            let cfg_val = call_rpc(&cli.socket, RpcMethod::GetConfig).await?;
            let cfg: AppConfig = serde_json::from_value(cfg_val)?;
            let profile_id = profile.unwrap_or_else(|| cfg.vpn.active_profile_id.clone());
            let prof = cfg
                .vpn
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| anyhow::anyhow!("找不到 profile: {profile_id}"))?;
            let user = username
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| prof.username.clone());
            let account = format!("{profile_id}:{user}");
            let service = if prof.keychain_service.is_empty() {
                DEFAULT_KEYCHAIN_SERVICE
            } else {
                &prof.keychain_service
            };

            let password = match read_keychain_password(service, &account) {
                Some(p) => p,
                None => {
                    let p = rpassword::prompt_password(format!("请输入 VPN 密码 ({user}): "))?;
                    if save_keychain && !p.is_empty() {
                        save_keychain_password(service, &account, &p)?;
                        println!("已保存密码至 macOS Keychain ({service})");
                    }
                    p
                }
            };

            let val = call_rpc(
                &cli.socket,
                RpcMethod::Connect {
                    profile_id: Some(profile_id),
                    username: Some(user),
                    password: Some(SecretString(password)),
                },
            )
            .await?;
            let snap: RuntimeSnapshot = serde_json::from_value(val)?;
            println!("已发起连接，当前状态={:?}", snap.status);
        }
        Commands::Off => {
            let val = call_rpc(&cli.socket, RpcMethod::Disconnect).await?;
            let snap: RuntimeSnapshot = serde_json::from_value(val)?;
            println!("已断开，当前状态={:?} route={:?}", snap.status, snap.active_route);
        }
        Commands::Doctor => {
            let val = call_rpc(&cli.socket, RpcMethod::Doctor).await?;
            let report: DoctorReport = serde_json::from_value(val)?;
            println!("BossVPN 系统诊断 ({})", report.generated_at);
            for check in report.checks {
                let badge = match check.status {
                    DoctorStatus::Pass => "[OK]  ",
                    DoctorStatus::Warn => "[WARN]",
                    DoctorStatus::Fail => "[FAIL]",
                };
                println!("{badge} {} — {}", check.title, check.detail);
                if let Some(hint) = check.fix_hint {
                    println!("       建议: {hint}");
                }
            }
        }
        Commands::FlclashRules => {
            let val = call_rpc(&cli.socket, RpcMethod::GetFlClashRules).await?;
            if let Some(yaml) = val.as_str() {
                print!("{yaml}");
            }
        }
        Commands::Logs { limit } => {
            let val = call_rpc(&cli.socket, RpcMethod::GetRecentLogs { limit: Some(limit) }).await?;
            let entries: Vec<LogEntry> = serde_json::from_value(val)?;
            for e in entries {
                println!("[{}] [{:?}/{:?}] {}", e.ts, e.source, e.level, e.line);
            }
        }
        Commands::Endpoints { action } => {
            let cfg_val = call_rpc(&cli.socket, RpcMethod::GetConfig).await?;
            let mut cfg: AppConfig = serde_json::from_value(cfg_val)?;
            match action {
                EndpointAction::List => {
                    for ep in &cfg.endpoints {
                        println!("{:<18} {:<20} {}  ({})", ep.id, ep.host, ep.name, ep.note);
                    }
                }
                EndpointAction::Set { id, host, name, note } => {
                    if let Some(ep) = cfg.endpoints.iter_mut().find(|e| e.id == id) {
                        ep.host = host;
                        if let Some(n) = name {
                            ep.name = n;
                        }
                        if let Some(nt) = note {
                            ep.note = nt;
                        }
                    } else {
                        cfg.endpoints.push(bossvpn_core::EndpointVar {
                            id: id.clone(),
                            name: name.unwrap_or(id),
                            host,
                            note: note.unwrap_or_default(),
                        });
                    }
                    let _ = call_rpc(&cli.socket, RpcMethod::SaveConfig { config: Box::new(cfg) }).await?;
                    println!("节点已更新并热生效。");
                }
            }
        }
        Commands::Services { action: ServiceAction::List } => {
            let cfg_val = call_rpc(&cli.socket, RpcMethod::GetConfig).await?;
            let cfg: AppConfig = serde_json::from_value(cfg_val)?;
            for svc in &cfg.services {
                println!(
                    "{} ({}) [{}] domains={} tls={} local={} -> vpn={}{}",
                    svc.name,
                    svc.id,
                    if svc.enabled { "on" } else { "off" },
                    svc.domains.join(","),
                    svc.tls_domains.join(","),
                    svc.local.upstream,
                    svc.vpn.upstream,
                    svc.vpn.path_prefix
                );
            }
        }
        Commands::Hosts { action } => {
            let cfg_val = call_rpc(&cli.socket, RpcMethod::GetConfig).await?;
            let mut cfg: AppConfig = serde_json::from_value(cfg_val)?;
            match action {
                HostAction::List => {
                    for a in &cfg.host_aliases {
                        println!(
                            "{:<28} {:?} [{}] local={} vpn={}",
                            a.domain,
                            a.mode,
                            if a.enabled { "on" } else { "off" },
                            a.local_host.as_deref().or(a.local_target.as_deref()).unwrap_or("-"),
                            a.vpn_host.as_deref().or(a.vpn_target.as_deref()).unwrap_or("-")
                        );
                    }
                }
                HostAction::Add {
                    domain,
                    local,
                    vpn,
                    name,
                    note,
                } => {
                    let dom = bossvpn_core::normalize_domain(&domain);
                    let id = dom.replace('.', "-");
                    cfg.host_aliases.retain(|a| a.domain != dom);
                    cfg.host_aliases.push(HostAlias {
                        id,
                        name: name.unwrap_or_else(|| dom.clone()),
                        domain: dom.clone(),
                        enabled: true,
                        mode: HostAliasMode::DirectHosts,
                        local_host: Some(local.clone()),
                        vpn_host: Some(vpn.unwrap_or(local)),
                        vip: None,
                        listen_port: None,
                        local_target: None,
                        vpn_target: None,
                        note: note.unwrap_or_default(),
                    });
                    let _ = call_rpc(&cli.socket, RpcMethod::SaveConfig { config: Box::new(cfg) }).await?;
                    println!("已添加内网主机域名 {dom} 并同步 /etc/hosts。");
                }
                HostAction::Remove { domain } => {
                    let dom = bossvpn_core::normalize_domain(&domain);
                    let before = cfg.host_aliases.len();
                    cfg.host_aliases.retain(|a| a.domain != dom);
                    if cfg.host_aliases.len() == before {
                        anyhow::bail!("未找到域名 {dom}");
                    }
                    let _ = call_rpc(&cli.socket, RpcMethod::SaveConfig { config: Box::new(cfg) }).await?;
                    println!("已移除 {dom}。");
                }
            }
        }
        Commands::VpnRoutes { action } => match action {
            RouteAction::List => {
                let val = call_rpc(&cli.socket, RpcMethod::GetState).await?;
                let snap: RuntimeSnapshot = serde_json::from_value(val)?;
                println!("=== .ovpn 原生网段 ===");
                for r in &snap.ovpn_routes {
                    println!("  {r}");
                }
                println!("=== 当前生效网段 ===");
                for r in &snap.effective_vpn_routes {
                    println!("  {r}");
                }
            }
            RouteAction::Add { cidr, note } => {
                let _ = call_rpc(
                    &cli.socket,
                    RpcMethod::AddVpnRoute {
                        profile_id: None,
                        cidr: cidr.clone(),
                        note,
                    },
                )
                .await?;
                println!("已添加分流网段 {cidr}（若已连接 VPN 将自动热下发至 utun）。");
            }
            RouteAction::Remove { cidr } => {
                let cfg_val = call_rpc(&cli.socket, RpcMethod::GetConfig).await?;
                let mut cfg: AppConfig = serde_json::from_value(cfg_val)?;
                if let Some(profile) = cfg.active_profile_mut() {
                    profile.custom_routes.retain(|r| r.cidr != cidr);
                }
                let _ = call_rpc(&cli.socket, RpcMethod::SaveConfig { config: Box::new(cfg) }).await?;
                println!("已移除自定义分流网段 {cidr}。");
            }
        },
    }

    Ok(())
}
