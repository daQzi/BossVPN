mod credentials;
mod ipc;
mod notify;

use bossvpn_core::{
    config::default_user_config_path, AppConfig, DoctorReport, LogEntry, RpcMethod,
    RuntimeSnapshot, SecretString, DEFAULT_KEYCHAIN_SERVICE,
};
use std::path::PathBuf;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[tauri::command]
async fn get_state() -> Result<RuntimeSnapshot, String> {
    ipc::call(RpcMethod::GetState)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_config() -> Result<AppConfig, String> {
    ipc::call(RpcMethod::GetConfig)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn save_config(config: AppConfig) -> Result<RuntimeSnapshot, String> {
    ipc::call(RpcMethod::SaveConfig {
        config: Box::new(config),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_vpn(
    profile_id: Option<String>,
    username: Option<String>,
) -> Result<RuntimeSnapshot, String> {
    let cfg: AppConfig = ipc::call(RpcMethod::GetConfig)
        .await
        .map_err(|e| e.to_string())?;
    let target_id = profile_id
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| cfg.vpn.active_profile_id.clone());
    let profile = cfg
        .vpn
        .profiles
        .iter()
        .find(|p| p.id == target_id)
        .ok_or_else(|| "请先导入或配置 .ovpn 文件".to_string())?;

    if profile.ovpn_path.trim().is_empty() {
        return Err("请先导入或粘贴 .ovpn 配置文件".into());
    }
    let user = username
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| profile.username.clone());
    if user.trim().is_empty() {
        return Err("请先填写 VPN 用户名并保存密码".into());
    }
    let service = if profile.keychain_service.is_empty() {
        DEFAULT_KEYCHAIN_SERVICE
    } else {
        &profile.keychain_service
    };
    let acc = credentials::account_name(&target_id, &user);
    let password = credentials::read_password(service, &acc)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| "未找到系统凭据库中的 VPN 密码，请先填写并保存账号密码".to_string())?;

    ipc::call(RpcMethod::Connect {
        profile_id: Some(target_id),
        username: Some(user),
        password: Some(SecretString(password)),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn disconnect_vpn() -> Result<RuntimeSnapshot, String> {
    let _guard = notify::UserDisconnectGuard::new();
    ipc::call(RpcMethod::Disconnect)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_ovpn(
    profile_id: String,
    name: Option<String>,
    content: String,
    username: Option<String>,
) -> Result<RuntimeSnapshot, String> {
    ipc::call(RpcMethod::ImportOvpn {
        profile_id,
        name,
        content,
        username,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_vpn_route(
    profile_id: Option<String>,
    cidr: String,
    note: Option<String>,
) -> Result<RuntimeSnapshot, String> {
    ipc::call(RpcMethod::AddVpnRoute {
        profile_id,
        cidr,
        note,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_doctor() -> Result<DoctorReport, String> {
    ipc::call(RpcMethod::Doctor)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_flclash_rules() -> Result<String, String> {
    ipc::call(RpcMethod::GetFlClashRules)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_recent_logs(limit: Option<usize>) -> Result<Vec<LogEntry>, String> {
    ipc::call(RpcMethod::GetRecentLogs { limit })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn has_saved_password(service: Option<String>, profile_id: String, username: String) -> bool {
    if username.trim().is_empty() {
        return false;
    }
    let svc = service
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_KEYCHAIN_SERVICE.to_string());
    let acc = credentials::account_name(&profile_id, username.trim());
    credentials::read_password(&svc, &acc).is_some()
}

#[tauri::command]
fn save_credentials(
    service: Option<String>,
    profile_id: String,
    username: String,
    password: String,
) -> Result<(), String> {
    let svc = service
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_KEYCHAIN_SERVICE.to_string());
    let acc = credentials::account_name(&profile_id, username.trim());
    credentials::save_password(&svc, &acc, &password).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("读取文件失败: {e}"))
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("写入文件失败: {e}"))
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[tauri::command]
fn open_maven_settings() -> Result<String, String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "无法定位用户主目录".to_string())?;
    let m2_dir = home.join(".m2");
    let settings = m2_dir.join("settings.xml");
    if settings.exists() {
        open_url(settings.to_string_lossy().to_string())?;
        Ok("已打开 settings.xml".into())
    } else {
        std::fs::create_dir_all(&m2_dir).map_err(|e| e.to_string())?;
        open_url(m2_dir.to_string_lossy().to_string())?;
        Ok("尚未创建 settings.xml，已打开 .m2 目录".into())
    }
}

#[tauri::command]
async fn install_service_uac(app: AppHandle) -> Result<(), String> {
    let resource_dir = app
        .path()
        .resource_dir()
        .map_err(|e| format!("无法获取资源目录: {e}"))?;
    let bin_dir = resource_dir.join("bin");
    let config_path = default_user_config_path();

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

        let cli_exe = bin_dir.join("bossvpn.exe");
        let daemon_exe = bin_dir.join("bossvpnd.exe");
        if !cli_exe.exists() || !daemon_exe.exists() {
            return Err(format!(
                "安装包内缺少 bossvpn.exe 或 bossvpnd.exe ({})",
                bin_dir.display()
            ));
        }

        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = cli_exe
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let params_str = format!(
            "install-daemon --config \"{}\" --binary \"{}\"",
            config_path.display(),
            daemon_exe.display()
        );
        let params: Vec<u16> = params_str
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_HIDE,
            )
        } as isize;
        if rc <= 32 {
            return Err(format!("UAC 提权启动失败或被取消 (code={rc})"));
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (bin_dir, config_path);
        Err("请在 Windows 系统上执行 Windows 服务安装".into())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "打开管理面板", true, None::<&str>)?;
            let connect_item =
                MenuItem::with_id(app, "connect", "连接公司 VPN", true, None::<&str>)?;
            let disconnect_item =
                MenuItem::with_id(app, "disconnect", "断开公司 VPN", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "彻底退出", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_item, &connect_item, &disconnect_item, &quit_item],
            )?;

            let tray_icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
            let _tray = TrayIconBuilder::with_id("bossvpn-tray")
                .icon(tray_icon)
                .tooltip("BossVPN")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "connect" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(e) = connect_vpn(None, None).await {
                                show_main_window(&handle);
                                let _ = handle.emit("tray:error", e);
                            }
                        });
                    }
                    "disconnect" => {
                        tauri::async_runtime::spawn(async move {
                            let _ = disconnect_vpn().await;
                        });
                    }
                    "quit" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = tokio::time::timeout(std::time::Duration::from_secs(6), async {
                                if let Ok(snap) = get_state().await {
                                    if matches!(
                                        snap.status,
                                        bossvpn_core::DaemonStatus::VpnReady
                                            | bossvpn_core::DaemonStatus::Connecting
                                            | bossvpn_core::DaemonStatus::Reconnecting
                                    ) || snap.active_route == bossvpn_core::RouteMode::Vpn
                                    {
                                        let _ = disconnect_vpn().await;
                                    }
                                }
                            })
                            .await;
                            handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            ipc::spawn_event_subscriber(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_config,
            save_config,
            connect_vpn,
            disconnect_vpn,
            import_ovpn,
            add_vpn_route,
            run_doctor,
            get_flclash_rules,
            get_recent_logs,
            has_saved_password,
            save_credentials,
            read_text_file,
            write_text_file,
            open_url,
            open_maven_settings,
            install_service_uac,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BossVPN Windows application");
}
