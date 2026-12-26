use anyhow::{anyhow, Result};
use bossvpn_core::{DaemonEvent, RpcMethod, RpcRequest, RpcResponse, DEFAULT_SOCKET_PATH};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use crate::notify::Notifier;

#[cfg(unix)]
async fn open_stream() -> Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(DEFAULT_SOCKET_PATH)
        .await
        .map_err(|e| anyhow!("无法连接 BossVPN 守护进程 ({DEFAULT_SOCKET_PATH}): {e}"))
}

#[cfg(windows)]
async fn open_stream() -> Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use tokio::net::windows::named_pipe::ClientOptions;
    let mut attempt = 0;
    loop {
        match ClientOptions::new().open(DEFAULT_SOCKET_PATH) {
            Ok(client) => return Ok(client),
            Err(e) if attempt < 8 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(80)).await;
                let _ = e;
            }
            Err(e) => {
                return Err(anyhow!(
                    "无法连接 BossVPN Windows 服务 ({DEFAULT_SOCKET_PATH}): {e}"
                ));
            }
        }
    }
}

async fn send_rpc_line<S>(stream: &mut S, req: &RpcRequest) -> Result<()>
where
    S: AsyncWrite + Unpin,
{
    let mut payload = serde_json::to_vec(req)?;
    payload.push(b'\n');
    stream.write_all(&payload).await?;
    stream.flush().await?;
    Ok(())
}

async fn call_raw(method: RpcMethod) -> Result<Value> {
    let mut stream = open_stream().await?;
    let req = RpcRequest { id: 1, method };
    send_rpc_line(&mut stream, &req).await?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        return Err(anyhow!("守护进程提前关闭连接"));
    }
    let resp: RpcResponse = serde_json::from_str(&line)?;
    if !resp.ok {
        return Err(anyhow!(
            "{}",
            resp.error.unwrap_or_else(|| "未知 RPC 错误".into())
        ));
    }
    Ok(resp.result.unwrap_or(Value::Null))
}

pub async fn call<T: DeserializeOwned>(method: RpcMethod) -> Result<T> {
    let val = call_raw(method).await?;
    Ok(serde_json::from_value(val)?)
}

async fn pump_events<S>(app: &AppHandle, stream: S, notifier: &mut Notifier) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let req = RpcRequest {
        id: 0,
        method: RpcMethod::SubscribeEvents,
    };
    send_rpc_line(&mut write_half, &req).await?;

    let mut lines = BufReader::new(read_half).lines();
    // Consume initial ack line
    let _ = lines.next_line().await?;

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(event) = serde_json::from_str::<DaemonEvent>(&line) {
            match event {
                DaemonEvent::StateChanged(snap) => {
                    let _ = app.emit("daemon:state", snap.clone());
                    notifier.on_state(app, &snap);
                }
                DaemonEvent::TrafficTick {
                    bytes_in,
                    bytes_out,
                    rate_in_bps,
                    rate_out_bps,
                } => {
                    let _ = app.emit(
                        "daemon:traffic",
                        serde_json::json!({
                            "bytesIn": bytes_in,
                            "bytesOut": bytes_out,
                            "rateInBps": rate_in_bps,
                            "rateOutBps": rate_out_bps,
                        }),
                    );
                }
                DaemonEvent::LogLine(entry) => {
                    let _ = app.emit("daemon:log", entry);
                }
                DaemonEvent::ConfigReloaded => {
                    let _ = app.emit("daemon:config-reloaded", ());
                }
            }
        }
    }
    Ok(())
}

pub fn spawn_event_subscriber(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut notifier = Notifier::default();
        loop {
            match open_stream().await {
                Ok(stream) => {
                    let _ = app.emit("daemon:online", true);
                    notifier.on_online(true);
                    let _ = pump_events(&app, stream, &mut notifier).await;
                }
                Err(_) => {}
            }
            notifier.on_online(false);
            notifier.check_offline(&app);
            let _ = app.emit("daemon:online", false);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}
