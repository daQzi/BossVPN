use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use bossvpn_core::FRP_DIR;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, Mutex};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::TunnelEvent;

struct Session {
    stop: CancellationToken,
    task: JoinHandle<()>,
}

struct TunPlan {
    command: Command,
    interface: String,
    port: u16,
}

fn available_utun() -> Result<String> {
    for index in 0..256 {
        let name = format!("utun{index}");
        let c_name = std::ffi::CString::new(name.as_str())?;
        if unsafe { libc::if_nametoindex(c_name.as_ptr()) } == 0 {
            return Ok(name);
        }
    }
    anyhow::bail!("FRP 找不到空闲的 macOS 虚拟网卡")
}

fn prepare_resolver_directory() -> Result<()> {
    // frp-vpn writes its per-domain resolver but does not create this parent.
    let dir = Path::new("/private/etc/resolver");
    if !dir.try_exists()? {
        std::fs::DirBuilder::new()
            .mode(0o755)
            .create(dir)
            .context("FRP 无法创建系统 DNS 配置目录")?;
    }
    let meta = dir.symlink_metadata()?;
    ensure!(
        meta.is_dir() && meta.uid() == 0 && meta.mode() & 0o022 == 0,
        "FRP 系统 DNS 配置目录权限异常"
    );
    Ok(())
}

#[derive(Default)]
pub struct FrpAdapter {
    session: Mutex<Option<Session>>,
}

fn check_installation() -> Result<()> {
    let directory = Path::new(FRP_DIR);
    let files = ["frp-connect", "frp-vpn", "frpc"].map(|name| directory.join(name));
    for path in directory
        .ancestors()
        .chain(files.iter().map(|p| p.as_path()))
    {
        let meta = path
            .symlink_metadata()
            .context("请先在概览安装 FRP 客户端")?;
        ensure!(
            meta.uid() == 0 && meta.mode() & 0o022 == 0,
            "FRP 安装路径权限异常，请重新安装"
        );
        ensure!(
            if path.parent() == Some(directory) {
                meta.is_file() && meta.mode() & 0o111 != 0
            } else {
                meta.is_dir()
            },
            "FRP 安装目录或可执行文件无效"
        );
    }
    Ok(())
}

#[derive(PartialEq, Debug)]
enum Notice {
    Proxy(u16),
    Ready,
    LoginRequired,
    Certificate,
    TunFailed,
    NetworkConfig,
}

// Match frp-connect's macOS user configuration directory, not the Linux
// path checked by the sample shell script. The client owns the contents.
fn has_session(home: &Path) -> bool {
    home.join("Library/Application Support/frp-connect/session.json")
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

// Never forward raw command output. It can contain account or session details.
fn classify(line: &str) -> Option<Notice> {
    if line.contains("x509:") || line.contains("failed to verify certificate") {
        Some(Notice::Certificate)
    } else if line.contains("会话已过期")
        || line.contains("请重新登录")
        || line.contains("请重新 login")
        || line.contains("未登录")
    {
        Some(Notice::LoginRequired)
    } else if line.contains("配置路由/DNS 失败") || line.contains("启动本地 DNS 中继失败")
    {
        Some(Notice::NetworkConfig)
    } else if line.contains("隧道已启动") && line.contains("SOCKS5") {
        let (_, endpoint) = line.split_once("127.0.0.1:")?;
        let port = endpoint.split(|c: char| !c.is_ascii_digit()).next()?;
        port.parse().ok().map(Notice::Proxy)
    } else if line.contains("已就绪") && !line.contains("未就绪") {
        Some(Notice::Ready)
    } else {
        None
    }
}

fn spawn_component(command: &mut Command, group: i32, tx: &mpsc::Sender<Notice>) -> Result<Child> {
    let mut child = command
        .process_group(group)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("无法启动 FRP 组件")?;
    tokio::spawn(read_notices(child.stdout.take().unwrap(), tx.clone()));
    tokio::spawn(read_notices(child.stderr.take().unwrap(), tx.clone()));
    Ok(child)
}

async fn read_notices(stream: impl AsyncRead + Unpin, tx: mpsc::Sender<Notice>) {
    let mut lines = BufReader::new(stream).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        if let Some(notice) = classify(&String::from_utf8_lossy(&line)) {
            if tx.send(notice).await.is_err() {
                return;
            }
        }
    }
}

impl FrpAdapter {
    pub async fn start(
        &self,
        config_path: &Path,
        insecure: bool,
        events: mpsc::Sender<TunnelEvent>,
    ) -> Result<()> {
        check_installation()?;
        // Use the same user's HOME as the interactive login, never root's default session.
        let home = config_path
            .ancestors()
            .nth(3)
            .filter(|dir| dir.join(".config/bossvpn/config.json") == config_path)
            .filter(|dir| dir.is_absolute() && dir.parent().is_some())
            .context("FRP 需要标准用户配置目录，请重新安装守护服务")?;
        ensure!(has_session(home), "请先登录 FRP，再连接");
        // The bundled --vpn launcher forces "frpvpn", which Darwin rejects.
        // Start the same two company tools with their public flags instead.
        // Only the local bridge sees the tunnel credentials.
        prepare_resolver_directory()?;
        let interface = available_utun()?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let mut vpn = Command::new(Path::new(FRP_DIR).join("frp-vpn"));
        vpn.current_dir(FRP_DIR)
            .arg("-tun")
            .arg(&interface)
            .arg("-socks")
            .arg(format!("127.0.0.1:{port}"));
        let mut command = Command::new(Path::new(FRP_DIR).join("frp-connect"));
        command
            .current_dir(FRP_DIR)
            .env("HOME", home)
            .arg("connect")
            .arg("--local-port")
            .arg(port.to_string());
        if insecure {
            command.arg("--insecure");
        }
        drop(listener);
        self.launch_pair(
            command,
            Some(TunPlan {
                command: vpn,
                interface,
                port,
            }),
            events,
        )
        .await
    }

    #[cfg(test)]
    pub(crate) async fn launch(
        &self,
        command: Command,
        events: mpsc::Sender<TunnelEvent>,
    ) -> Result<()> {
        self.launch_pair(command, None, events).await
    }

    async fn launch_pair(
        &self,
        mut command: Command,
        mut plan: Option<TunPlan>,
        events: mpsc::Sender<TunnelEvent>,
    ) -> Result<()> {
        let mut session = self.session.lock().await;
        ensure!(
            !session.as_ref().is_some_and(|s| !s.task.is_finished()),
            "FRP 正在运行"
        );
        let (tx, mut rx) = mpsc::channel(8);
        let mut child = spawn_component(&mut command, 0, &tx)?;
        let group = child.id().context("FRP 进程无法识别")? as i32;
        let stop = CancellationToken::new();
        let cancel = stop.clone();
        let task = tokio::spawn(async move {
            let mut stopping = false;
            let mut ready = false;
            let mut failure = None;
            let mut tun: Option<Child> = None;
            let mut interface = None;
            let status = loop {
                tokio::select! {
                    result = child.wait() => break result,
                    _ = async { tun.as_mut().unwrap().wait().await }, if tun.is_some() => {
                        tun = None;
                        if !cancel.is_cancelled() {
                            failure.get_or_insert(Notice::TunFailed);
                            cancel.cancel();
                        }
                    }
                    _ = cancel.cancelled(), if !stopping => {
                        stopping = true;
                        // Match terminal Ctrl+C, including frp-vpn which restores routes and DNS.
                        unsafe { libc::killpg(group, libc::SIGINT); }
                    }
                    Some(notice) = rx.recv() => match notice {
                        Notice::Proxy(port) if !stopping && plan.as_ref().is_some_and(|p| p.port == port) => {
                            let mut next = plan.take().unwrap();
                            match spawn_component(&mut next.command, group, &tx) {
                                Ok(process) => {
                                    tun = Some(process);
                                    interface = Some(next.interface);
                                }
                                Err(_) => {
                                    failure = Some(Notice::TunFailed);
                                    cancel.cancel();
                                }
                            }
                        }
                        Notice::Ready if plan.is_none() && !ready && !cancel.is_cancelled() => {
                            ready = true;
                            let _ = events.send(TunnelEvent::Connected {
                                tunnel_ip: String::new(), utun: interface.clone(),
                            }).await;
                        }
                        Notice::LoginRequired | Notice::Certificate | Notice::NetworkConfig => {
                            failure.get_or_insert(notice);
                            cancel.cancel();
                        }
                        _ => {}
                    }
                }
            };
            // The parent may exit before its TUN child or the final login error.
            if !stopping && unsafe { libc::killpg(group, 0) } == 0 {
                unsafe {
                    libc::killpg(group, libc::SIGINT);
                }
            }
            if let Some(mut process) = tun {
                let _ = process.wait().await;
            }
            drop(tx);
            while unsafe { libc::killpg(group, 0) } == 0 {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let _ = tokio::time::timeout(Duration::from_millis(300), async {
                while let Some(notice) = rx.recv().await {
                    if matches!(
                        notice,
                        Notice::Certificate | Notice::LoginRequired | Notice::NetworkConfig
                    ) {
                        failure = Some(notice);
                    }
                }
            })
            .await;
            let reason = if failure == Some(Notice::Certificate) {
                Some(
                    "无法验证 FRP 服务器身份，请向管理员核对证书。已保留本机登录记录。".to_string(),
                )
            } else if failure == Some(Notice::LoginRequired) {
                Some("FRP 会话已失效，请重新登录".to_string())
            } else if failure == Some(Notice::NetworkConfig) {
                Some("FRP 未能设置系统路由或 DNS，已停止连接".to_string())
            } else if failure == Some(Notice::TunFailed) {
                Some("FRP 虚拟网卡启动失败或意外退出，已停止连接".to_string())
            } else if cancel.is_cancelled() {
                None
            } else {
                let code = status
                    .ok()
                    .and_then(|s| s.code())
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "信号".into());
                Some(format!(
                    "FRP 已退出（{code}），请检查网络、证书和登录有效期"
                ))
            };
            let _ = events.send(TunnelEvent::Exited { reason }).await;
        });
        *session = Some(Session { stop, task });
        Ok(())
    }

    pub async fn is_running(&self) -> bool {
        self.session
            .lock()
            .await
            .as_ref()
            .is_some_and(|session| !session.task.is_finished())
    }

    pub async fn stop(&self, seconds: u64) -> Result<()> {
        let mut session = self.session.lock().await;
        if let Some(active) = session.as_mut() {
            if !active.task.is_finished() {
                active.stop.cancel();
                tokio::time::timeout(Duration::from_secs(seconds.max(1)), &mut active.task)
                    .await
                    .context("FRP 尚未完成退出，暂不能启动另一条线路")??;
            }
        }
        *session = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_bridge() -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "trap 'exit 0' INT; echo '隧道已启动，免密 SOCKS5: 127.0.0.1:45000（本地）'; while :; do sleep 1; done"]);
        command
    }

    #[tokio::test]
    async fn waits_for_tun_before_reporting_ready_and_restores_on_stop() {
        let dir = tempfile::tempdir().unwrap();
        let adapter = FrpAdapter::default();
        let (tx, mut rx) = mpsc::channel(4);
        let mut command = Command::new("/bin/sh");
        command.current_dir(dir.path()).args([
            "-c",
            "trap 'touch restored; exit 0' INT; echo '[vpn] 已就绪' >&2; while :; do sleep 1; done",
        ]);
        let plan = TunPlan {
            command,
            interface: "utun13".into(),
            port: 45000,
        };
        adapter
            .launch_pair(mock_bridge(), Some(plan), tx)
            .await
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(4), rx.recv())
            .await
            .unwrap();
        assert!(
            matches!(event, Some(TunnelEvent::Connected { utun: Some(name), .. }) if name == "utun13")
        );
        adapter.stop(4).await.unwrap();
        assert!(dir.path().join("restored").is_file());
        assert!(matches!(
            rx.recv().await,
            Some(TunnelEvent::Exited { reason: None })
        ));
    }

    #[tokio::test]
    async fn stops_bridge_when_mac_dns_setup_fails() {
        let adapter = FrpAdapter::default();
        let (tx, mut rx) = mpsc::channel(4);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "echo '配置路由/DNS 失败: private-data' >&2; exit 1"]);
        let plan = TunPlan {
            command,
            interface: "utun13".into(),
            port: 45000,
        };
        adapter
            .launch_pair(mock_bridge(), Some(plan), tx)
            .await
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(4), rx.recv())
            .await
            .unwrap();
        assert!(
            matches!(event, Some(TunnelEvent::Exited { reason: Some(msg) })
            if msg.contains("DNS") && !msg.contains("private-data"))
        );
        adapter.stop(4).await.unwrap();
    }

    #[test]
    fn looks_for_nonempty_macos_session_only() {
        let home = tempfile::tempdir().unwrap();
        let old = home.path().join(".config/frp-connect");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("session.json"), b"fixture").unwrap();
        assert!(!has_session(home.path()));
        let folder = home.path().join("Library/Application Support/frp-connect");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("session.json");
        std::fs::write(&file, b"").unwrap();
        assert!(!has_session(home.path()));
        std::fs::write(file, b"fixture").unwrap();
        assert!(has_session(home.path()));
    }

    #[tokio::test]
    async fn reports_certificate_error_separately_from_login_failure() {
        let adapter = FrpAdapter::default();
        let (tx, mut rx) = mpsc::channel(4);
        let mut client = Command::new("/bin/sh");
        client.args([
            "-c",
            "echo 'private-data: x509: certificate invalid' >&2; exit 1",
        ]);
        adapter.launch(client, tx).await.unwrap();
        let event = tokio::time::timeout(Duration::from_secs(3), rx.recv())
            .await
            .unwrap();
        let Some(TunnelEvent::Exited {
            reason: Some(reason),
        }) = event
        else {
            panic!("expected certificate error");
        };
        assert!(reason.contains("证书"));
        assert!(!reason.contains("重新登录"));
        assert!(!reason.contains("private-data"));
    }

    #[tokio::test]
    async fn reports_expiry_without_forwarding_raw_output() {
        let adapter = FrpAdapter::default();
        let (tx, mut rx) = mpsc::channel(4);
        let mut client = Command::new("/bin/sh");
        client.args(["-c", "echo 'private-data: 请重新 login' >&2; exit 1"]);
        adapter.launch(client, tx).await.unwrap();
        let event = tokio::time::timeout(Duration::from_secs(3), rx.recv())
            .await
            .unwrap();
        match event {
            Some(TunnelEvent::Exited {
                reason: Some(reason),
            }) => {
                assert!(reason.contains("重新登录"));
                assert!(!reason.contains("private-data"));
            }
            other => panic!("expected an authentication error, got {other:?}"),
        }
    }
}
