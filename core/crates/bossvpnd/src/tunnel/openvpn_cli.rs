use std::fs::{self, File};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use async_trait::async_trait;
use bossvpn_core::{build_runtime_ovpn, LogLevel, VpnProfile};
use ipnet::Ipv4Net;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command as TokioCommand};
use tokio::sync::{mpsc, Mutex};
use zeroize::Zeroize;

use super::{TunnelAdapter, TunnelCredentials, TunnelEvent};

#[derive(Debug, PartialEq, Eq)]
pub enum MgmtAction {
    HoldRelease,
    NeedAuth,
    AuthFailed(String),
    State {
        state: String,
        desc: String,
        local_ip: Option<String>,
    },
    ByteCount {
        bytes_in: u64,
        bytes_out: u64,
    },
    Log {
        level: LogLevel,
        message: String,
    },
    Fatal(String),
}

pub fn escape_mgmt_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn parse_mgmt_line(line: &str) -> Option<MgmtAction> {
    let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
    if trimmed.starts_with(">HOLD:") {
        return Some(MgmtAction::HoldRelease);
    }
    if let Some(rest) = trimmed.strip_prefix(">PASSWORD:") {
        if rest.contains("Need 'Auth'") {
            return Some(MgmtAction::NeedAuth);
        }
        if rest.contains("Verification Failed") {
            return Some(MgmtAction::AuthFailed(rest.to_string()));
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(">STATE:") {
        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() >= 2 {
            let state = parts[1].to_string();
            let desc = parts.get(2).copied().unwrap_or("").to_string();
            let local_ip = parts
                .get(3)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(String::from);
            return Some(MgmtAction::State {
                state,
                desc,
                local_ip,
            });
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(">BYTECOUNT:") {
        let (in_s, out_s) = rest.split_once(',')?;
        let bytes_in = in_s.trim().parse::<u64>().ok()?;
        let bytes_out = out_s.trim().parse::<u64>().ok()?;
        return Some(MgmtAction::ByteCount {
            bytes_in,
            bytes_out,
        });
    }
    if let Some(rest) = trimmed.strip_prefix(">LOG:") {
        let parts: Vec<&str> = rest.splitn(3, ',').collect();
        if parts.len() == 3 {
            let flags = parts[1];
            let level = if flags.contains('F') || flags.contains('E') {
                LogLevel::Error
            } else if flags.contains('W') {
                LogLevel::Warn
            } else if flags.contains('D') {
                LogLevel::Debug
            } else {
                LogLevel::Info
            };
            let msg = parts[2].to_string();
            if msg.contains("AUTH_FAILED") {
                return Some(MgmtAction::AuthFailed(
                    "用户名或密码认证失败 (AUTH_FAILED)".into(),
                ));
            }
            return Some(MgmtAction::Log {
                level,
                message: msg,
            });
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(">FATAL:") {
        return Some(MgmtAction::Fatal(rest.to_string()));
    }
    None
}

pub fn find_utun_for_ip(target_ip: &str) -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        let output = Command::new("/sbin/ifconfig").output().ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut current_iface: Option<String> = None;
        let needle = format!("inet {target_ip} ");
        for line in text.lines() {
            if !line.starts_with('\t') && !line.starts_with(' ') {
                if let Some((iface, _)) = line.split_once(':') {
                    current_iface = Some(iface.trim().to_string());
                }
            } else if line.contains(&needle) {
                if let Some(ref iface) = current_iface {
                    if iface.starts_with("utun") {
                        return Some(iface.clone());
                    }
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = format!(
            "(Get-NetIPAddress -IPAddress '{}' -ErrorAction SilentlyContinue | Select-Object -First 1).InterfaceIndex",
            target_ip
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let idx = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if idx.is_empty() {
            None
        } else {
            Some(format!("if:{idx}"))
        }
    }
}

struct RunningSession {
    child: Child,
    mgmt_artifact_path: PathBuf,
    runtime_ovpn_path: PathBuf,
    stop_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct OpenVpnCliAdapter {
    runtime_dir: PathBuf,
    run_as_root: bool,
    session: Arc<Mutex<Option<RunningSession>>>,
}

impl OpenVpnCliAdapter {
    pub fn new(runtime_dir: PathBuf, run_as_root: bool) -> Self {
        Self {
            runtime_dir,
            run_as_root,
            session: Arc::new(Mutex::new(None)),
        }
    }

    #[cfg(unix)]
    async fn connect_mgmt_unix(path: &Path) -> Result<tokio::net::UnixStream> {
        let mut last_err = None;
        for _ in 0..40 {
            match tokio::net::UnixStream::connect(path).await {
                Ok(stream) => return Ok(stream),
                Err(e) => {
                    last_err = Some(e);
                    tokio::time::sleep(Duration::from_millis(125)).await;
                }
            }
        }
        Err(anyhow::anyhow!(
            "timed out connecting to OpenVPN management socket {}: {:?}",
            path.display(),
            last_err
        ))
    }

    #[cfg(windows)]
    async fn connect_mgmt_tcp(port: u16, password: &str) -> Result<tokio::net::TcpStream> {
        let mut last_err = None;
        for _ in 0..40 {
            match tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                Ok(mut stream) => {
                    let mut buf = [0u8; 256];
                    let _ = tokio::time::timeout(
                        Duration::from_secs(2),
                        tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
                    )
                    .await;
                    let auth = format!("{password}\n");
                    stream.write_all(auth.as_bytes()).await?;
                    stream.flush().await?;
                    return Ok(stream);
                }
                Err(e) => {
                    last_err = Some(e);
                    tokio::time::sleep(Duration::from_millis(125)).await;
                }
            }
        }
        Err(anyhow::anyhow!(
            "timed out connecting to OpenVPN management TCP port {port}: {:?}",
            last_err
        ))
    }

    fn write_runtime_ovpn(&self, content: &str) -> Result<PathBuf> {
        fs::create_dir_all(&self.runtime_dir)
            .with_context(|| format!("create runtime dir {}", self.runtime_dir.display()))?;
        let path = self.runtime_dir.join("runtime.ovpn");
        {
            let mut f = File::create(&path).with_context(|| format!("create {}", path.display()))?;
            f.write_all(content.as_bytes())?;
            f.sync_all()?;
        }
        #[cfg(unix)]
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        Ok(path)
    }

    fn spawn_mgmt_loop<S>(
        stream: S,
        creds: Option<TunnelCredentials>,
        events: mpsc::Sender<TunnelEvent>,
        mut stop_rx: tokio::sync::oneshot::Receiver<()>,
        session_ref: Arc<Mutex<Option<RunningSession>>>,
        child_id: Option<u32>,
    ) where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        tokio::spawn(async move {
            let (read_half, mut write_half) = tokio::io::split(stream);
            let mut lines = BufReader::new(read_half).lines();
            let session_creds = creds;
            let mut auth_failed = false;
            let mut rapid_auth_attempts: u32 = 0;
            let mut last_auth_at: Option<Instant> = None;
            let mut auth_replies: u32 = 0;

            let _ = write_half
                .write_all(b"state on\nbytecount 2\nlog on\n")
                .await;

            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        let _ = write_half.write_all(b"signal SIGTERM\n").await;
                        let _ = write_half.flush().await;
                        break;
                    }
                    next = lines.next_line() => {
                        let Ok(Some(line)) = next else {
                            break;
                        };
                        if let Some(action) = parse_mgmt_line(&line) {
                            match action {
                                MgmtAction::HoldRelease => {
                                    let _ = write_half.write_all(b"hold release\n").await;
                                    let _ = write_half.flush().await;
                                }
                                MgmtAction::NeedAuth => {
                                    if let Some(ref c) = session_creds {
                                        let now = Instant::now();
                                        if last_auth_at
                                            .map(|t| now.duration_since(t) > Duration::from_secs(30))
                                            .unwrap_or(true)
                                        {
                                            rapid_auth_attempts = 0;
                                        }
                                        rapid_auth_attempts += 1;
                                        last_auth_at = Some(now);
                                        if rapid_auth_attempts > 3 {
                                            auth_failed = true;
                                            let _ = events
                                                .send(TunnelEvent::AuthFailed {
                                                    reason: "OpenVPN 连续多次请求认证但未通过，请检查用户名或密码".into(),
                                                })
                                                .await;
                                            let _ = write_half.write_all(b"signal SIGTERM\n").await;
                                            let _ = write_half.flush().await;
                                            break;
                                        }

                                        let mut u = escape_mgmt_value(&c.username);
                                        let mut p = escape_mgmt_value(&c.password);
                                        let mut cmd_u = format!("username \"Auth\" \"{u}\"\n");
                                        let mut cmd_p = format!("password \"Auth\" \"{p}\"\n");
                                        let _ = write_half.write_all(cmd_u.as_bytes()).await;
                                        let _ = write_half.write_all(cmd_p.as_bytes()).await;
                                        let _ = write_half.flush().await;
                                        u.zeroize();
                                        p.zeroize();
                                        cmd_u.zeroize();
                                        cmd_p.zeroize();

                                        auth_replies += 1;
                                        if auth_replies > 1 {
                                            let _ = events
                                                .send(TunnelEvent::Log {
                                                    level: LogLevel::Info,
                                                    line: format!("已自动响应 OpenVPN 密钥重协商 / 重连认证（第 {auth_replies} 次）"),
                                                })
                                                .await;
                                        }
                                    } else {
                                        auth_failed = true;
                                        let _ = events.send(TunnelEvent::AuthFailed {
                                            reason: "OpenVPN 需要用户名和密码，但未提供凭据（请在系统凭据库中保存）".into(),
                                        }).await;
                                        let _ = write_half.write_all(b"signal SIGTERM\n").await;
                                        let _ = write_half.flush().await;
                                        break;
                                    }
                                }
                                MgmtAction::AuthFailed(reason) => {
                                    auth_failed = true;
                                    let _ = events.send(TunnelEvent::AuthFailed { reason }).await;
                                    let _ = write_half.write_all(b"signal SIGTERM\n").await;
                                    break;
                                }
                                MgmtAction::State { state, desc, local_ip } => {
                                    match state.as_str() {
                                        "CONNECTED" => {
                                            rapid_auth_attempts = 0;
                                            let ip = local_ip.unwrap_or_default();
                                            let utun = if ip.is_empty() {
                                                None
                                            } else {
                                                find_utun_for_ip(&ip)
                                            };
                                            let _ = events.send(TunnelEvent::Connected {
                                                tunnel_ip: ip,
                                                utun,
                                            }).await;
                                        }
                                        "RECONNECTING" => {
                                            let _ = events.send(TunnelEvent::Reconnecting {
                                                detail: desc,
                                            }).await;
                                        }
                                        "CONNECTING" | "WAIT" | "AUTH" | "GET_CONFIG" | "ASSIGN_IP" | "ADD_ROUTES" => {
                                            let _ = events.send(TunnelEvent::Connecting {
                                                detail: format!("{state}: {desc}"),
                                            }).await;
                                        }
                                        "EXITING" => {
                                            if !auth_failed {
                                                let _ = events.send(TunnelEvent::Log {
                                                    level: LogLevel::Info,
                                                    line: format!("OpenVPN EXITING: {desc}"),
                                                }).await;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                MgmtAction::ByteCount { bytes_in, bytes_out } => {
                                    let _ = events.send(TunnelEvent::Traffic { bytes_in, bytes_out }).await;
                                }
                                MgmtAction::Log { level, message } => {
                                    if message.contains("TLS: move_session")
                                        || message.contains("Initialization Sequence Completed")
                                    {
                                        rapid_auth_attempts = 0;
                                    }
                                    let _ = events.send(TunnelEvent::Log { level, line: message }).await;
                                }
                                MgmtAction::Fatal(msg) => {
                                    let _ = events.send(TunnelEvent::Log { level: LogLevel::Error, line: msg.clone() }).await;
                                    let _ = events.send(TunnelEvent::Exited { reason: Some(msg) }).await;
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            {
                // Keep a switching client waiting until this process has released its routes.
                // A delayed reader must never remove a replacement session.
                let mut guard = session_ref.lock().await;
                if let Some(sess) = guard.as_mut().filter(|s| s.child.id() == child_id) {
                    let _ = tokio::time::timeout(Duration::from_secs(5), sess.child.wait()).await;
                    let _ = sess.child.kill().await;
                    let _ = fs::remove_file(&sess.runtime_ovpn_path);
                    let _ = fs::remove_file(&sess.mgmt_artifact_path);
                    *guard = None;
                }
            }
            if !auth_failed {
                let _ = events.send(TunnelEvent::Exited { reason: None }).await;
            }
        });
    }
}

#[async_trait]
impl TunnelAdapter for OpenVpnCliAdapter {
    async fn start(
        &self,
        profile: &VpnProfile,
        ovpn_source: &str,
        creds: Option<TunnelCredentials>,
        events: mpsc::Sender<TunnelEvent>,
    ) -> Result<()> {
        if self.is_running().await {
            anyhow::bail!("OpenVPN session is already running");
        }

        let bin = bossvpn_core::resolve_openvpn_binary(&profile.openvpn_binary).ok_or_else(
            || {
                anyhow::anyhow!(
                    "OpenVPN binary not found (configured: {}). Please reinstall BossVPN.",
                    profile.openvpn_binary
                )
            },
        )?;

        let sanitized =
            build_runtime_ovpn(ovpn_source, profile).context("build sanitized runtime .ovpn")?;
        let runtime_ovpn_path = self.write_runtime_ovpn(&sanitized)?;

        let mut cmd = TokioCommand::new(&bin);
        cmd.arg("--config").arg(&runtime_ovpn_path);

        #[cfg(unix)]
        let mgmt_artifact_path = {
            let sock_path = self.runtime_dir.join("ovpn-mgmt.sock");
            let _ = fs::remove_file(&sock_path);
            cmd.arg("--management").arg(&sock_path).arg("unix");
            if self.run_as_root {
                cmd.args(["--management-client-user", "root"]);
            }
            sock_path
        };

        #[cfg(windows)]
        let (mgmt_artifact_path, mgmt_port, mgmt_pass) = {
            let _ = self.run_as_root;
            let probe = std::net::TcpListener::bind("127.0.0.1:0")?;
            let port = probe.local_addr()?.port();
            drop(probe);

            let mut rnd = [0u8; 16];
            getrandom::getrandom(&mut rnd)
                .map_err(|e| anyhow::anyhow!("generate management password: {e}"))?;
            let pass: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
            let pass_path = self.runtime_dir.join("ovpn-mgmt.pass");
            fs::write(&pass_path, format!("{pass}\n"))?;
            cmd.args(["--management", "127.0.0.1", &port.to_string()])
                .arg(&pass_path);
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            (pass_path, port, pass)
        };

        cmd.args([
            "--management-hold",
            "--management-query-passwords",
            "--auth-nocache",
            "--verb",
            "3",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .with_context(|| format!("spawn {}", bin.display()))?;

        if let Some(stderr) = child.stderr.take() {
            let ev_stderr = events.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = ev_stderr
                        .send(TunnelEvent::Log {
                            level: LogLevel::Warn,
                            line,
                        })
                        .await;
                }
            });
        }

        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let session_ref = Arc::clone(&self.session);

        #[cfg(unix)]
        let stream = match Self::connect_mgmt_unix(&mgmt_artifact_path).await {
            Ok(s) => s,
            Err(e) => {
                let _ = child.kill().await;
                let _ = fs::remove_file(&runtime_ovpn_path);
                let _ = fs::remove_file(&mgmt_artifact_path);
                return Err(e);
            }
        };

        #[cfg(windows)]
        let stream = match Self::connect_mgmt_tcp(mgmt_port, &mgmt_pass).await {
            Ok(s) => s,
            Err(e) => {
                let _ = child.kill().await;
                let _ = fs::remove_file(&runtime_ovpn_path);
                let _ = fs::remove_file(&mgmt_artifact_path);
                return Err(e);
            }
        };

        let child_id = child.id();
        {
            let mut guard = self.session.lock().await;
            *guard = Some(RunningSession {
                child,
                mgmt_artifact_path,
                runtime_ovpn_path,
                stop_tx: Some(stop_tx),
            });
        }

        Self::spawn_mgmt_loop(stream, creds, events, stop_rx, session_ref, child_id);
        Ok(())
    }

    async fn stop(&self, timeout_seconds: u64) -> Result<()> {
        let mut sess_opt = {
            let mut guard = self.session.lock().await;
            if let Some(ref mut sess) = *guard {
                if let Some(tx) = sess.stop_tx.take() {
                    let _ = tx.send(());
                }
            }
            guard.take()
        };

        if let Some(ref mut sess) = sess_opt {
            let wait_res = tokio::time::timeout(
                Duration::from_secs(timeout_seconds.max(1)),
                sess.child.wait(),
            )
            .await;
            if wait_res.is_err() {
                let _ = sess.child.kill().await;
                let _ = sess.child.wait().await;
            }
            let _ = fs::remove_file(&sess.runtime_ovpn_path);
            let _ = fs::remove_file(&sess.mgmt_artifact_path);
        }
        Ok(())
    }

    async fn apply_live_routes(
        &self,
        utun: &str,
        added: &[Ipv4Net],
        removed: &[Ipv4Net],
    ) -> Result<()> {
        #[cfg(not(target_os = "windows"))]
        {
            for net in removed {
                let cidr = net.trunc().to_string();
                let _ = Command::new("/sbin/route")
                    .args(["-n", "delete", "-net", &cidr, "-interface", utun])
                    .status();
            }
            for net in added {
                let cidr = net.trunc().to_string();
                let status = Command::new("/sbin/route")
                    .args(["-n", "add", "-net", &cidr, "-interface", utun])
                    .status()
                    .with_context(|| format!("route add {cidr} via {utun}"))?;
                if !status.success() {
                    tracing::warn!("route -n add -net {cidr} -interface {utun} exited {status}");
                }
            }
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let if_index = utun.strip_prefix("if:").unwrap_or(utun);
            for net in removed {
                let t = net.trunc();
                let _ = Command::new("route")
                    .args([
                        "DELETE",
                        &t.network().to_string(),
                        "MASK",
                        &t.netmask().to_string(),
                    ])
                    .creation_flags(0x0800_0000)
                    .status();
            }
            for net in added {
                let t = net.trunc();
                let status = Command::new("route")
                    .args([
                        "ADD",
                        &t.network().to_string(),
                        "MASK",
                        &t.netmask().to_string(),
                        "0.0.0.0",
                        "IF",
                        if_index,
                    ])
                    .creation_flags(0x0800_0000)
                    .status()
                    .with_context(|| format!("route ADD {t} IF {if_index}"))?;
                if !status.success() {
                    tracing::warn!("route ADD {t} IF {if_index} exited {status}");
                }
            }
            Ok(())
        }
    }

    async fn is_running(&self) -> bool {
        let mut guard = self.session.lock().await;
        if let Some(ref mut sess) = *guard {
            match sess.child.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                    return false;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_mgmt_values_safely() {
        assert_eq!(escape_mgmt_value(r#"pa"ss\word"#), r#"pa\"ss\\word"#);
        assert_eq!(escape_mgmt_value("abc\ndef\r"), "abcdef");
    }

    #[test]
    fn parses_openvpn_management_protocol_lines() {
        assert_eq!(
            parse_mgmt_line(">HOLD:Waiting for hold release:0"),
            Some(MgmtAction::HoldRelease)
        );
        assert_eq!(
            parse_mgmt_line(">PASSWORD:Need 'Auth' username/password"),
            Some(MgmtAction::NeedAuth)
        );
        assert_eq!(
            parse_mgmt_line(">PASSWORD:Verification Failed: 'Auth'"),
            Some(MgmtAction::AuthFailed("Verification Failed: 'Auth'".into()))
        );
        assert_eq!(
            parse_mgmt_line(">STATE:1700000000,CONNECTED,SUCCESS,10.8.0.6,203.0.113.10,19797,,"),
            Some(MgmtAction::State {
                state: "CONNECTED".into(),
                desc: "SUCCESS".into(),
                local_ip: Some("10.8.0.6".into()),
            })
        );
        assert_eq!(
            parse_mgmt_line(">BYTECOUNT:12345,6789"),
            Some(MgmtAction::ByteCount {
                bytes_in: 12345,
                bytes_out: 6789,
            })
        );
        assert!(matches!(
            parse_mgmt_line(">LOG:1700000000,E,AUTH: Received control message: AUTH_FAILED"),
            Some(MgmtAction::AuthFailed(_))
        ));
        assert!(matches!(
            parse_mgmt_line(">LOG:1700000000,I,Initialization Sequence Completed"),
            Some(MgmtAction::Log {
                level: LogLevel::Info,
                ..
            })
        ));
    }

    async fn read_mgmt_line(reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>) -> String {
        let mut line = String::new();
        let n = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .expect("timed out reading management line")
            .expect("failed reading management line");
        assert!(n > 0, "unexpected EOF on management stream");
        line.trim_end_matches(&['\r', '\n'][..]).to_string()
    }

    #[tokio::test]
    async fn reanswers_need_auth_on_tls_soft_reset_and_reconnect() {
        let (daemon_stream, mock_ovpn) = tokio::io::duplex(4096);
        let (mock_read, mut mock_write) = tokio::io::split(mock_ovpn);
        let mut reader = BufReader::new(mock_read);
        let (ev_tx, mut ev_rx) = mpsc::channel(64);
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let session_ref = Arc::new(Mutex::new(None));

        OpenVpnCliAdapter::spawn_mgmt_loop(
            daemon_stream,
            Some(TunnelCredentials {
                username: "alice".into(),
                password: "s3cr3t".into(),
            }),
            ev_tx,
            stop_rx,
            session_ref,
            None,
        );

        assert_eq!(read_mgmt_line(&mut reader).await, "state on");
        assert_eq!(read_mgmt_line(&mut reader).await, "bytecount 2");
        assert_eq!(read_mgmt_line(&mut reader).await, "log on");

        mock_write
            .write_all(b">HOLD:Waiting for hold release:0\n>PASSWORD:Need 'Auth' username/password\n")
            .await
            .unwrap();
        assert_eq!(read_mgmt_line(&mut reader).await, "hold release");
        assert_eq!(read_mgmt_line(&mut reader).await, "username \"Auth\" \"alice\"");
        assert_eq!(read_mgmt_line(&mut reader).await, "password \"Auth\" \"s3cr3t\"");

        mock_write
            .write_all(b">STATE:1700000000,CONNECTED,SUCCESS,10.8.0.11,203.0.113.10,19797,,\n")
            .await
            .unwrap();

        // Simulate 1-hour TLS soft reset requiring re-authentication.
        mock_write
            .write_all(b">LOG:1700003600,I,TLS: soft reset sec=3600/3600\n>PASSWORD:Need 'Auth' username/password\n")
            .await
            .unwrap();
        assert_eq!(read_mgmt_line(&mut reader).await, "username \"Auth\" \"alice\"");
        assert_eq!(read_mgmt_line(&mut reader).await, "password \"Auth\" \"s3cr3t\"");

        // Simulate subsequent successful session promotion + another reconnect auth prompt.
        mock_write
            .write_all(b">LOG:1700003601,I,TLS: move_session: dest=TM_ACTIVE src=TM_INITIAL\n>PASSWORD:Need 'Auth' username/password\n")
            .await
            .unwrap();
        assert_eq!(read_mgmt_line(&mut reader).await, "username \"Auth\" \"alice\"");
        assert_eq!(read_mgmt_line(&mut reader).await, "password \"Auth\" \"s3cr3t\"");

        stop_tx.send(()).unwrap();
        assert_eq!(read_mgmt_line(&mut reader).await, "signal SIGTERM");

        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_millis(200), ev_rx.recv()).await {
            assert!(
                !matches!(ev, TunnelEvent::AuthFailed { .. }),
                "unexpected AuthFailed during soft reset: {ev:?}"
            );
        }
    }

    #[tokio::test]
    async fn aborts_after_repeated_rapid_auth_prompts_without_success() {
        let (daemon_stream, mock_ovpn) = tokio::io::duplex(4096);
        let (mock_read, mut mock_write) = tokio::io::split(mock_ovpn);
        let mut reader = BufReader::new(mock_read);
        let (ev_tx, mut ev_rx) = mpsc::channel(64);
        let (_stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let session_ref = Arc::new(Mutex::new(None));

        OpenVpnCliAdapter::spawn_mgmt_loop(
            daemon_stream,
            Some(TunnelCredentials {
                username: "alice".into(),
                password: "wrong".into(),
            }),
            ev_tx,
            stop_rx,
            session_ref,
            None,
        );

        assert_eq!(read_mgmt_line(&mut reader).await, "state on");
        assert_eq!(read_mgmt_line(&mut reader).await, "bytecount 2");
        assert_eq!(read_mgmt_line(&mut reader).await, "log on");

        for _ in 0..3 {
            mock_write
                .write_all(b">PASSWORD:Need 'Auth' username/password\n")
                .await
                .unwrap();
            assert_eq!(read_mgmt_line(&mut reader).await, "username \"Auth\" \"alice\"");
            assert_eq!(read_mgmt_line(&mut reader).await, "password \"Auth\" \"wrong\"");
        }

        // 4th prompt within 30s without CONNECTED or TLS: move_session aborts safely.
        mock_write
            .write_all(b">PASSWORD:Need 'Auth' username/password\n")
            .await
            .unwrap();
        assert_eq!(read_mgmt_line(&mut reader).await, "signal SIGTERM");

        let mut saw_auth_failed = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_millis(200), ev_rx.recv()).await {
            if matches!(ev, TunnelEvent::AuthFailed { .. }) {
                saw_auth_failed = true;
            }
        }
        assert!(saw_auth_failed, "expected AuthFailed on repeated rapid auth prompts");
    }
}
