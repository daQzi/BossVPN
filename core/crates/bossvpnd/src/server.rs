use std::sync::Arc;

use anyhow::Result;
use bossvpn_core::{DaemonEvent, RpcMethod, RpcRequest, RpcResponse};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::state::DaemonStateMachine;

#[cfg(unix)]
mod unix_ipc {
    use super::*;
    use std::fs;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use tokio::net::{UnixListener, UnixStream};

    fn get_peer_uid(stream: &UnixStream) -> Result<u32> {
        #[cfg(target_os = "macos")]
        unsafe {
            let mut cred: libc::xucred = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::xucred>() as libc::socklen_t;
            let rc = libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERCRED,
                &mut cred as *mut _ as *mut libc::c_void,
                &mut len,
            );
            if rc != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(cred.cr_uid)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let cred = stream.peer_cred()?;
            Ok(cred.uid())
        }
    }

    pub async fn run(
        socket_path: &Path,
        allowed_uid: u32,
        sm: Arc<DaemonStateMachine>,
        cancel: CancellationToken,
    ) -> Result<()> {
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let _ = fs::remove_file(socket_path);
        let listener = UnixListener::bind(socket_path)?;
        let _ = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o660));

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = fs::remove_file(socket_path);
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else {
                        continue;
                    };
                    match get_peer_uid(&stream) {
                        Ok(uid) if uid == 0 || uid == allowed_uid => {}
                        Ok(uid) => {
                            tracing::warn!("rejected unauthorized IPC client uid={uid} (allowed={allowed_uid})");
                            continue;
                        }
                        Err(e) => {
                            tracing::warn!("failed to verify IPC peer UID: {e}");
                            continue;
                        }
                    }
                    let sm_clone = Arc::clone(&sm);
                    tokio::spawn(async move {
                        if let Err(e) = handle_client(stream, sm_clone).await {
                            tracing::debug!("IPC client closed: {e}");
                        }
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod windows_ipc {
    use super::*;
    use std::path::Path;
    use tokio::net::windows::named_pipe::ServerOptions;

    pub async fn run(
        pipe_path: &Path,
        _allowed_uid: u32,
        sm: Arc<DaemonStateMachine>,
        cancel: CancellationToken,
    ) -> Result<()> {
        let pipe_name = pipe_path.to_string_lossy().to_string();
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe_name)?;

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    break;
                }
                res = server.connect() => {
                    if let Err(e) = res {
                        tracing::warn!("named pipe connect error: {e}");
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        continue;
                    }
                    let connected = server;
                    // Immediately allocate next instance so concurrent UI + tray + CLI clients never block
                    server = ServerOptions::new().create(&pipe_name)?;
                    let sm_clone = Arc::clone(&sm);
                    tokio::spawn(async move {
                        if let Err(e) = handle_client(connected, sm_clone).await {
                            tracing::debug!("IPC client closed: {e}");
                        }
                    });
                }
            }
        }
        Ok(())
    }
}

pub async fn run_ipc_server(
    socket_path: &std::path::Path,
    allowed_uid: u32,
    sm: Arc<DaemonStateMachine>,
    cancel: CancellationToken,
) -> Result<()> {
    #[cfg(unix)]
    {
        unix_ipc::run(socket_path, allowed_uid, sm, cancel).await
    }
    #[cfg(windows)]
    {
        windows_ipc::run(socket_path, allowed_uid, sm, cancel).await
    }
}

async fn write_json_line<W: AsyncWriteExt + Unpin, T: serde::Serialize>(
    writer: &mut W,
    value: &T,
) -> Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await?;
    Ok(())
}

async fn handle_client<S>(stream: S, sm: Arc<DaemonStateMachine>) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut lines = BufReader::new(read_half).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let req: RpcRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                write_json_line(
                    &mut write_half,
                    &RpcResponse::failure(0, format!("bad request: {e}")),
                )
                .await?;
                continue;
            }
        };

        let id = req.id;
        match req.method {
            RpcMethod::SubscribeEvents => {
                let mut rx = sm.subscribe();
                let snap = sm.snapshot().await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                write_json_line(&mut write_half, &DaemonEvent::StateChanged(snap)).await?;
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            if write_json_line(&mut write_half, &ev).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                return Ok(());
            }
            RpcMethod::GetState => {
                let snap = sm.snapshot().await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
            }
            RpcMethod::Connect {
                profile_id,
                username,
                password,
            } => match sm.connect(profile_id, username, password).await {
                Ok(snap) => {
                    write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                }
                Err(e) => {
                    write_json_line(&mut write_half, &RpcResponse::failure(id, e.to_string()))
                        .await?;
                }
            },
            #[cfg(target_os = "macos")]
            RpcMethod::ConnectFrp { insecure } => {
                let response = match sm.connect_frp(insecure).await {
                    Ok(snap) => RpcResponse::success(id, &snap),
                    Err(e) => RpcResponse::failure(id, e.to_string()),
                };
                write_json_line(&mut write_half, &response).await?;
            }
            RpcMethod::Disconnect => match sm.disconnect().await {
                Ok(snap) => {
                    write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                }
                Err(e) => {
                    write_json_line(&mut write_half, &RpcResponse::failure(id, e.to_string()))
                        .await?;
                }
            },
            RpcMethod::GetConfig => {
                let cfg = sm.get_config().await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &cfg)).await?;
            }
            RpcMethod::SaveConfig { config } => match sm.save_config(*config).await {
                Ok(snap) => {
                    write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                }
                Err(e) => {
                    write_json_line(&mut write_half, &RpcResponse::failure(id, e.to_string()))
                        .await?;
                }
            },
            RpcMethod::ImportOvpn {
                profile_id,
                name,
                content,
                username,
            } => match sm.import_ovpn(profile_id, name, content, username).await {
                Ok(snap) => {
                    write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                }
                Err(e) => {
                    write_json_line(&mut write_half, &RpcResponse::failure(id, e.to_string()))
                        .await?;
                }
            },
            RpcMethod::AddVpnRoute {
                profile_id,
                cidr,
                note,
            } => match sm.add_vpn_route(profile_id, cidr, note).await {
                Ok(snap) => {
                    write_json_line(&mut write_half, &RpcResponse::success(id, &snap)).await?;
                }
                Err(e) => {
                    write_json_line(&mut write_half, &RpcResponse::failure(id, e.to_string()))
                        .await?;
                }
            },
            RpcMethod::Doctor => {
                let report = sm.doctor().await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &report)).await?;
            }
            RpcMethod::GetFlClashRules => {
                let yaml = sm.flclash_rules().await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &yaml)).await?;
            }
            RpcMethod::GetRecentLogs { limit } => {
                let logs = sm.recent_logs(limit.unwrap_or(200)).await;
                write_json_line(&mut write_half, &RpcResponse::success(id, &logs)).await?;
            }
        }
    }
    Ok(())
}
