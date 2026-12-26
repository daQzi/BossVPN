mod doctor;
mod hosts;
mod proxy;
mod server;
mod state;
mod tcp_forward;
mod tls;
mod tunnel;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use bossvpn_core::{
    config::default_user_config_path, AppConfig, ProxyConfig, VpnConfig, DEFAULT_CA_DIR,
    DEFAULT_HOSTS_FILE, DEFAULT_RUNTIME_DIR, DEFAULT_SOCKET_PATH,
};
use clap::Parser;
use tokio_util::sync::CancellationToken;

use crate::hosts::HostsManager;
use crate::proxy::ProxyEngine;
use crate::state::DaemonStateMachine;
use crate::tcp_forward::TcpForwardManager;
use crate::tls::LocalCaManager;
use crate::tunnel::openvpn_cli::OpenVpnCliAdapter;

#[derive(Debug, Parser, Clone)]
#[command(name = "bossvpnd", about = "BossVPN privileged daemon")]
struct Args {
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, default_value = DEFAULT_SOCKET_PATH)]
    socket: PathBuf,
    #[arg(long, default_value = DEFAULT_RUNTIME_DIR)]
    runtime_dir: PathBuf,
    #[arg(long, default_value = DEFAULT_CA_DIR)]
    ca_dir: PathBuf,
    #[arg(long, default_value = DEFAULT_HOSTS_FILE)]
    hosts_file: PathBuf,
    #[arg(long)]
    no_system_hosts: bool,
    #[arg(long)]
    no_lo0_alias: bool,
    #[arg(long)]
    allowed_uid: Option<u32>,
    #[arg(long)]
    service: bool,
}

fn default_empty_config() -> AppConfig {
    AppConfig {
        schema_version: 2,
        proxy: ProxyConfig::default(),
        endpoints: vec![],
        vpn: VpnConfig {
            active_profile_id: String::new(),
            connect_timeout_seconds: 30,
            disconnect_timeout_seconds: 15,
            profiles: vec![],
        },
        services: vec![],
        host_aliases: vec![],
        quick_links: vec![],
    }
}

async fn run_daemon(args: Args, cancel: CancellationToken) -> Result<()> {
    #[cfg(unix)]
    let euid = unsafe { libc::geteuid() };
    #[cfg(not(unix))]
    let euid = 0u32;

    let allowed_uid = args.allowed_uid.unwrap_or(euid);
    let config_path = args.config.unwrap_or_else(default_user_config_path);

    let config = if config_path.exists() {
        AppConfig::load_from_path(&config_path)
            .with_context(|| format!("load config {}", config_path.display()))?
    } else {
        tracing::warn!(
            "config {} not found; starting with empty config",
            config_path.display()
        );
        default_empty_config()
    };

    let ca = if config.proxy.enable_local_tls {
        Some(LocalCaManager::load_or_create(&args.ca_dir)?)
    } else {
        None
    };

    let proxy = Arc::new(ProxyEngine::new(ca.clone())?);
    let tcp_forward = Arc::new(TcpForwardManager::new(!args.no_lo0_alias));

    let mut hosts = HostsManager::system_default();
    hosts.hosts_file = args.hosts_file;
    if args.no_system_hosts {
        hosts.enabled = false;
        hosts.flush_dns = false;
    }

    let tunnel = Arc::new(OpenVpnCliAdapter::new(
        args.runtime_dir.clone(),
        euid == 0,
    ));

    let sm = DaemonStateMachine::initialize(
        config_path,
        config.clone(),
        Arc::clone(&proxy),
        Arc::clone(&tcp_forward),
        hosts,
        ca,
        tunnel,
    )
    .await?;

    let http_addr: SocketAddr = config.proxy.http_listen.parse()?;
    if let Err(e) = proxy.start_http(http_addr, cancel.clone()).await {
        tracing::error!("failed to bind HTTP proxy on {http_addr}: {e}");
    }
    if config.proxy.enable_local_tls {
        let https_addr: SocketAddr = config.proxy.https_listen.parse()?;
        if let Err(e) = proxy.start_https(https_addr, cancel.clone()).await {
            tracing::error!("failed to bind HTTPS proxy on {https_addr}: {e}");
        }
    }

    let ipc_cancel = cancel.clone();
    let ipc_sm = Arc::clone(&sm);
    let sock_path = args.socket.clone();
    let ipc_task = tokio::spawn(async move {
        if let Err(e) = server::run_ipc_server(&sock_path, allowed_uid, ipc_sm, ipc_cancel).await {
            tracing::error!("IPC server error: {e}");
        }
    });

    tracing::info!(
        "bossvpnd started (socket={}, allowed_uid={}, http={}, https={})",
        args.socket.display(),
        allowed_uid,
        config.proxy.http_listen,
        config.proxy.https_listen
    );

    cancel.cancelled().await;
    sm.shutdown().await;
    let _ = ipc_task.await;
    Ok(())
}

#[cfg(windows)]
mod win_service {
    use super::*;
    use std::ffi::OsString;
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows_service::{
        define_windows_service,
        service::{
            ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
            ServiceType,
        },
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
    };

    static SERVICE_ARGS: OnceLock<Args> = OnceLock::new();
    define_windows_service!(ffi_service_main, service_main);

    pub fn dispatch(args: Args) -> Result<()> {
        let _ = SERVICE_ARGS.set(args);
        service_dispatcher::start(bossvpn_core::DEFAULT_WINDOWS_SERVICE_NAME, ffi_service_main)
            .context("start Windows service dispatcher")
    }

    fn service_main(_arguments: Vec<OsString>) {
        let cancel = CancellationToken::new();
        let cancel_handler = cancel.clone();
        let Ok(status_handle) = service_control_handler::register(
            bossvpn_core::DEFAULT_WINDOWS_SERVICE_NAME,
            move |control_event| match control_event {
                ServiceControl::Stop | ServiceControl::Shutdown => {
                    cancel_handler.cancel();
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                _ => ServiceControlHandlerResult::NotImplemented,
            },
        ) else {
            return;
        };

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });

        let args = SERVICE_ARGS.get().cloned().unwrap_or_else(Args::parse);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build();
        let code = match rt {
            Ok(runtime) => match runtime.block_on(run_daemon(args, cancel)) {
                Ok(()) => 0,
                Err(e) => {
                    tracing::error!("service daemon error: {e:#}");
                    1
                }
            },
            Err(_) => 1,
        };

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });
    }
}

fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("failed to install rustls ring CryptoProvider"))?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    #[cfg(windows)]
    if args.service {
        return win_service::dispatch(args);
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let cancel = CancellationToken::new();
        let sig_cancel = cancel.clone();
        tokio::spawn(async move {
            #[cfg(unix)]
            {
                let mut sigterm =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("install SIGTERM handler");
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => tracing::info!("received SIGINT"),
                    _ = sigterm.recv() => tracing::info!("received SIGTERM"),
                }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
                tracing::info!("received Ctrl+C");
            }
            sig_cancel.cancel();
        });
        run_daemon(args, cancel).await
    })
}
