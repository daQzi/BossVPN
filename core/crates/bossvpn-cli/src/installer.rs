#[cfg(not(target_os = "windows"))]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use bossvpn_core::{
    save_config_atomic, AppConfig, CA_COMMON_NAME, DEFAULT_CA_DIR, DEFAULT_DAEMON_BIN,
    DEFAULT_RUNTIME_DIR, DEFAULT_SOCKET_PATH, HOSTS_BEGIN_MARKER, HOSTS_END_MARKER,
    HOSTS_ORIGINAL_PATH, HOSTS_STATE_PATH,
};

#[cfg(unix)]
fn require_root() -> Result<()> {
    let euid = unsafe { libc::geteuid() };
    if euid != 0 {
        anyhow::bail!("此命令需要管理员权限，请使用 sudo 运行");
    }
    Ok(())
}

#[cfg(unix)]
fn lookup_user_info(username: &str) -> Result<(u32, u32, PathBuf)> {
    let c_name = std::ffi::CString::new(username)?;
    unsafe {
        let pw = libc::getpwnam(c_name.as_ptr());
        if pw.is_null() {
            anyhow::bail!("找不到系统用户: {username}");
        }
        let uid = (*pw).pw_uid;
        let gid = (*pw).pw_gid;
        let home = std::ffi::CStr::from_ptr((*pw).pw_dir)
            .to_string_lossy()
            .into_owned();
        Ok((uid, gid, PathBuf::from(home)))
    }
}

#[cfg(unix)]
fn chown_path(path: &Path, uid: u32, gid: u32) {
    let _ = Command::new("/usr/sbin/chown")
        .args([format!("{uid}:{gid}")])
        .arg(path)
        .status();
}

#[cfg(unix)]
fn install_file_atomic(src: &Path, dest: &Path, mode: u32) -> Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow::anyhow!("目标路径缺少父目录: {}", dest.display()))?;
    fs::create_dir_all(parent)?;

    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("binary");
    let tmp = parent.join(format!(".{file_name}.new.{}", std::process::id()));
    let _ = fs::remove_file(&tmp);

    fs::copy(src, &tmp).with_context(|| {
        format!("copy {} -> {}", src.display(), tmp.display())
    })?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    let _ = Command::new("/usr/bin/xattr")
        .args(["-d", "com.apple.quarantine"])
        .arg(&tmp)
        .status();
    chown_path(&tmp, 0, 0);

    // Replace via rename so Apple Silicon always sees a fresh inode & code-signature blob.
    fs::rename(&tmp, dest).with_context(|| {
        let _ = fs::remove_file(&tmp);
        format!("rename {} -> {}", tmp.display(), dest.display())
    })?;
    Ok(())
}

/// Only the explicit, administrator-authorized installer accepts a source path.
/// The daemon executes a fixed set of files in a root-owned directory.
#[cfg(target_os = "macos")]
pub fn install_frp(source: &Path) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;

    require_root()?;
    let dest = Path::new(bossvpn_core::FRP_DIR);
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    for path in parent.ancestors() {
        let meta = path.symlink_metadata()?;
        anyhow::ensure!(meta.is_dir() && meta.uid() == 0 && meta.mode() & 0o022 == 0,
            "FRP 系统目录权限异常: {}", path.display());
    }
    let stage = parent.join(format!(".frp-install-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let result = (|| -> Result<()> {
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o755))?;
        for name in ["frp-connect", "frpc", "frp-vpn"] {
            let src = source.join(name);
            anyhow::ensure!(src.symlink_metadata().is_ok_and(|m| m.is_file()), "缺少有效的 {name}");
            let file = stage.join(name);
            fs::copy(&src, &file)
                .with_context(|| format!("复制 {name} 失败，请确认可访问组件目录"))?;
            // macOS clonefile can preserve the source user's ownership even under sudo.
            std::os::unix::fs::chown(&file, Some(0), Some(0))?;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
            anyhow::ensure!(file.symlink_metadata()?.uid() == 0, "{name} 所有者异常");
            let status = Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict"]).arg(file).status()?;
            anyhow::ensure!(status.success(), "{name} 签名校验未通过");
        }
        if dest.try_exists()? {
            anyhow::ensure!(dest.symlink_metadata()?.is_dir(), "FRP 安装目录无效");
            let src = std::ffi::CString::new(stage.as_os_str().as_bytes())?;
            let dst = std::ffi::CString::new(dest.as_os_str().as_bytes())?;
            // Swap all three binaries together, leaving the old version in the staging directory.
            if unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_SWAP) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        } else {
            fs::rename(&stage, dest)?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(stage);
    result
}

#[cfg(unix)]
fn extract_plist_label(plist_text: &str) -> Option<String> {
    let key_idx = plist_text.find("<key>Label</key>")?;
    let after_key = &plist_text[key_idx + "<key>Label</key>".len()..];
    let start_tag = after_key.find("<string>")?;
    let rest = &after_key[start_tag + "<string>".len()..];
    let end_tag = rest.find("</string>")?;
    let label = rest[..end_tag].trim();
    if label.is_empty() {
        None
    } else {
        Some(label.to_string())
    }
}

#[cfg(unix)]
fn is_legacy_boss_daemon_plist(file_name: &str, content: &str, current_plist_name: &str) -> bool {
    if file_name == current_plist_name || !file_name.ends_with(".plist") {
        return false;
    }
    file_name.ends_with(".bossvpn.daemon.plist")
        || content.contains("/usr/local/libexec/bossvpn/bossvpnd")
        || content.contains("/usr/local/bin/bossvpnd")
}

#[cfg(unix)]
fn bootout_legacy_boss_daemons(current_plist: &str) {
    let launch_dir = Path::new("/Library/LaunchDaemons");
    let current_name = Path::new(current_plist)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("com.bossvpn.daemon.plist");
    let Ok(entries) = fs::read_dir(launch_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        if !is_legacy_boss_daemon_plist(name, &content, current_name) {
            continue;
        }
        let label = extract_plist_label(&content)
            .unwrap_or_else(|| name.trim_end_matches(".plist").to_string());
        println!("正在清理旧版 LaunchDaemon: {label}");
        let _ = Command::new("/bin/launchctl")
            .args(["bootout", &format!("system/{label}")])
            .status();
        let _ = fs::remove_file(&path);
    }
}

#[cfg(unix)]
pub fn install_daemon(
    target_user: Option<String>,
    _config_override: Option<PathBuf>,
    binary_override: Option<PathBuf>,
) -> Result<()> {
    use bossvpn_core::{
        DEFAULT_CLI_INSTALL_PATH, DEFAULT_CLI_MARKER_PATH, DEFAULT_DAEMON_LABEL,
        DEFAULT_DAEMON_LIBEXEC_DIR, DEFAULT_DAEMON_PLIST, DEFAULT_LEGACY_DAEMON_BIN,
    };
    use chrono::Local;

    require_root()?;

    let user = target_user
        .or_else(|| std::env::var("SUDO_USER").ok())
        .ok_or_else(|| anyhow::anyhow!("请通过 --user <username> 指定桌面用户"))?;
    let (uid, gid, home) = lookup_user_info(&user)?;
    let config_dir = home.join(".config").join("bossvpn");
    let config_path = config_dir.join("config.json");

    if !config_path.exists() {
        println!(
            "未找到已有配置，正在创建公司默认模板: {}",
            config_path.display()
        );
        fs::create_dir_all(config_dir.join("profiles"))?;
        let template = AppConfig::company_default_template();
        save_config_atomic(&config_path, &template)?;
        chown_path(&config_dir, uid, gid);
        chown_path(&config_dir.join("profiles"), uid, gid);
        chown_path(&config_path, uid, gid);
    }

    let daemon_src = binary_override.unwrap_or_else(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.parent()
            .map(|p| p.join("bossvpnd"))
            .unwrap_or_else(|| PathBuf::from("bossvpnd"))
    });
    if !daemon_src.exists() {
        anyhow::bail!("未找到 bossvpnd 二进制: {}", daemon_src.display());
    }

    let backup_dir = PathBuf::from("/var/backups/company-network").join(format!(
        "bossvpn-install-{}",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    fs::create_dir_all(&backup_dir)?;
    let _ = fs::copy("/etc/hosts", backup_dir.join("hosts"));
    let _ = fs::copy("/etc/pf.conf", backup_dir.join("pf.conf"));

    let gui_domain = format!("gui/{uid}");
    let _ = gui_domain;
    let legacy_sys = home.join("bin/company-network-system");
    if legacy_sys.exists() {
        println!("正在卸载旧版 PF 规则与 hosts 区块...");
        let _ = Command::new(&legacy_sys).arg("uninstall").status();
    }

    // Stop existing daemon(s) BEFORE replacing binaries so Apple Silicon never sees a truncated mmap'd inode.
    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &format!("system/{DEFAULT_DAEMON_LABEL}")])
        .status();
    bootout_legacy_boss_daemons(DEFAULT_DAEMON_PLIST);
    std::thread::sleep(std::time::Duration::from_millis(300));

    let libexec_dir = PathBuf::from(DEFAULT_DAEMON_LIBEXEC_DIR);
    fs::create_dir_all(&libexec_dir)?;
    let daemon_dest = PathBuf::from(DEFAULT_DAEMON_BIN);
    install_file_atomic(&daemon_src, &daemon_dest, 0o755).with_context(|| {
        format!(
            "install {} -> {}",
            daemon_src.display(),
            daemon_dest.display()
        )
    })?;
    let _ = fs::remove_file(DEFAULT_LEGACY_DAEMON_BIN);

    if let Some(src_bin_dir) = daemon_src.parent() {
        let ovpn_src = src_bin_dir.join("openvpn");
        if ovpn_src.exists() {
            let ovpn_dest = libexec_dir.join("openvpn");
            install_file_atomic(&ovpn_src, &ovpn_dest, 0o755)?;
            println!("已安装内置 OpenVPN 内核: {}", ovpn_dest.display());

            if let Some(src_resources) = src_bin_dir.parent() {
                let lib_src_dir = src_resources.join("lib");
                if lib_src_dir.is_dir() {
                    let lib_dest_dir = libexec_dir.join("lib");
                    fs::create_dir_all(&lib_dest_dir)?;
                    for entry in fs::read_dir(&lib_src_dir)? {
                        let entry = entry?;
                        let path = entry.path();
                        if path.extension().and_then(|s| s.to_str()) == Some("dylib") {
                            let dest = lib_dest_dir.join(entry.file_name());
                            install_file_atomic(&path, &dest, 0o644)?;
                        }
                    }
                    println!("已安装内置 OpenVPN 动态库: {}", lib_dest_dir.display());
                }
            }
        }

        let cli_src = src_bin_dir.join("bossvpn");
        let chosen_cli = if cli_src.exists() {
            Some(cli_src)
        } else {
            std::env::current_exe().ok()
        };
        if let Some(src_cli) = chosen_cli {
            let cli_dest = PathBuf::from(DEFAULT_CLI_INSTALL_PATH);
            if install_file_atomic(&src_cli, &cli_dest, 0o755).is_ok() {
                let _ = fs::write(DEFAULT_CLI_MARKER_PATH, "installed\n");
            }
        }
    }

    fs::create_dir_all(DEFAULT_RUNTIME_DIR)?;
    let _ = Command::new("/usr/sbin/chown")
        .args(["root:staff", DEFAULT_RUNTIME_DIR])
        .status();
    fs::set_permissions(DEFAULT_RUNTIME_DIR, fs::Permissions::from_mode(0o750))?;

    let log_dir = PathBuf::from("/var/log/bossvpn");
    fs::create_dir_all(&log_dir)?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{DEFAULT_DAEMON_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{DEFAULT_DAEMON_BIN}</string>
        <string>--config</string>
        <string>{}</string>
        <string>--socket</string>
        <string>{DEFAULT_SOCKET_PATH}</string>
        <string>--runtime-dir</string>
        <string>{DEFAULT_RUNTIME_DIR}</string>
        <string>--ca-dir</string>
        <string>{DEFAULT_CA_DIR}</string>
        <string>--allowed-uid</string>
        <string>{uid}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>StandardOutPath</key>
    <string>/var/log/bossvpn/daemon.stdout.log</string>
    <key>StandardErrorPath</key>
    <string>/var/log/bossvpn/daemon.stderr.log</string>
</dict>
</plist>
"#,
        config_path.display()
    );
    fs::write(DEFAULT_DAEMON_PLIST, plist)?;
    fs::set_permissions(DEFAULT_DAEMON_PLIST, fs::Permissions::from_mode(0o644))?;

    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &format!("system/{DEFAULT_DAEMON_LABEL}")])
        .status();
    let status = Command::new("/bin/launchctl")
        .args(["bootstrap", "system", DEFAULT_DAEMON_PLIST])
        .status()
        .context("launchctl bootstrap BossVPN daemon")?;
    if !status.success() {
        anyhow::bail!("launchctl bootstrap failed with {status}");
    }

    let ca_cert = Path::new(DEFAULT_CA_DIR).join("root.crt");
    for _ in 0..20 {
        if ca_cert.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if ca_cert.exists() {
        println!("正在信任 BossVPN Local CA ({})...", ca_cert.display());
        let trust_status = Command::new("/usr/bin/security")
            .args([
                "add-trusted-cert",
                "-d",
                "-r",
                "trustRoot",
                "-k",
                "/Library/Keychains/System.keychain",
            ])
            .arg(&ca_cert)
            .status();
        if !matches!(trust_status, Ok(s) if s.success()) {
            eprintln!("警告：自动信任本地 CA 失败，可稍后手工执行: sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain \"{}\"", ca_cert.display());
        }
    }

    println!("BossVPN 守护进程安装完成！");
    println!("备份目录: {}", backup_dir.display());
    println!("验证命令: bossvpn doctor");
    Ok(())
}

#[cfg(unix)]
pub fn uninstall_daemon() -> Result<()> {
    use bossvpn_core::{
        DEFAULT_CLI_INSTALL_PATH, DEFAULT_CLI_MARKER_PATH, DEFAULT_DAEMON_LABEL,
        DEFAULT_DAEMON_LIBEXEC_DIR, DEFAULT_DAEMON_PLIST, DEFAULT_LEGACY_DAEMON_BIN,
    };
    require_root()?;

    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &format!("system/{DEFAULT_DAEMON_LABEL}")])
        .status();
    bootout_legacy_boss_daemons(DEFAULT_DAEMON_PLIST);
    let _ = fs::remove_file(DEFAULT_DAEMON_PLIST);
    if Path::new(DEFAULT_CLI_MARKER_PATH).exists() {
        let _ = fs::remove_file(DEFAULT_CLI_INSTALL_PATH);
    }
    let _ = fs::remove_file(DEFAULT_LEGACY_DAEMON_BIN);
    let _ = fs::remove_dir_all(DEFAULT_DAEMON_LIBEXEC_DIR);
    #[cfg(target_os = "macos")]
    let _ = fs::remove_dir_all(bossvpn_core::FRP_DIR);
    let _ = fs::remove_dir_all(DEFAULT_RUNTIME_DIR);

    let ca_cert = Path::new(DEFAULT_CA_DIR).join("root.crt");
    if ca_cert.exists() {
        let _ = Command::new("/usr/bin/security")
            .args(["remove-trusted-cert", "-d"])
            .arg(&ca_cert)
            .status();
    }
    let _ = Command::new("/usr/bin/security")
        .args([
            "delete-certificate",
            "-c",
            CA_COMMON_NAME,
            "/Library/Keychains/System.keychain",
        ])
        .status();

    if let Ok(existing) = fs::read_to_string("/etc/hosts") {
        let mut out = String::new();
        let mut skip = false;
        for line in existing.lines() {
            let t = line.trim();
            if t == HOSTS_BEGIN_MARKER {
                skip = true;
                continue;
            }
            if t == HOSTS_END_MARKER {
                skip = false;
                continue;
            }
            if !skip {
                out.push_str(line);
                out.push('\n');
            }
        }
        if let Ok(orig) = fs::read_to_string(HOSTS_ORIGINAL_PATH) {
            if !orig.trim().is_empty() {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&orig);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        fs::write("/etc/hosts", out)?;
        let _ = fs::remove_file(HOSTS_STATE_PATH);
        let _ = fs::remove_file(HOSTS_ORIGINAL_PATH);
        let _ = Command::new("/usr/bin/dscacheutil")
            .arg("-flushcache")
            .status();
        let _ = Command::new("/usr/bin/killall")
            .args(["-HUP", "mDNSResponder"])
            .status();
    }

    println!("BossVPN 守护进程已卸载，/etc/hosts 与本地根证书已清理。");
    Ok(())
}

#[cfg(windows)]
pub fn install_daemon(
    _target_user: Option<String>,
    config_override: Option<PathBuf>,
    binary_override: Option<PathBuf>,
) -> Result<()> {
    use bossvpn_core::{
        DEFAULT_BACKUP_ROOT, DEFAULT_HOSTS_FILE, DEFAULT_WINDOWS_SERVICE_NAME,
    };
    use chrono::Local;
    use std::fs;
    use std::os::windows::process::CommandExt;

    let install_dir = PathBuf::from(r"C:\Program Files\BossVPN");
    fs::create_dir_all(&install_dir)?;
    fs::create_dir_all(DEFAULT_RUNTIME_DIR)?;
    fs::create_dir_all(DEFAULT_CA_DIR)?;

    let config_path =
        config_override.unwrap_or_else(bossvpn_core::config::default_user_config_path);
    if !config_path.exists() {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent.join("profiles"))?;
        }
        let template = AppConfig::company_default_template();
        save_config_atomic(&config_path, &template)?;
        println!("已生成默认公司配置模板: {}", config_path.display());
    }

    let daemon_src = binary_override.unwrap_or_else(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.parent()
            .map(|p| p.join("bossvpnd.exe"))
            .unwrap_or_else(|| PathBuf::from("bossvpnd.exe"))
    });
    if !daemon_src.exists() {
        anyhow::bail!("未找到 bossvpnd.exe: {}", daemon_src.display());
    }

    // Backup Windows hosts file
    let backup_dir = PathBuf::from(DEFAULT_BACKUP_ROOT).join(format!(
        "install-{}",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    let _ = fs::create_dir_all(&backup_dir);
    let _ = fs::copy(DEFAULT_HOSTS_FILE, backup_dir.join("hosts"));

    // Stop existing service before replacing binaries
    let _ = Command::new("sc.exe")
        .args(["stop", DEFAULT_WINDOWS_SERVICE_NAME])
        .creation_flags(0x0800_0000)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(600));

    let daemon_dest = PathBuf::from(DEFAULT_DAEMON_BIN);
    fs::copy(&daemon_src, &daemon_dest)?;

    if let Some(src_dir) = daemon_src.parent() {
        let cli_src = src_dir.join("bossvpn.exe");
        if cli_src.exists() {
            let _ = fs::copy(&cli_src, install_dir.join("bossvpn.exe"));
        }
        let ovpn_src_dir = src_dir.join("openvpn");
        if ovpn_src_dir.is_dir() {
            let ovpn_dest_dir = install_dir.join("openvpn");
            fs::create_dir_all(&ovpn_dest_dir)?;
            for entry in fs::read_dir(&ovpn_src_dir)? {
                let entry = entry?;
                let p = entry.path();
                if p.is_file() {
                    let _ = fs::copy(&p, ovpn_dest_dir.join(entry.file_name()));
                }
            }
            println!("已安装内置 OpenVPN 目录: {}", ovpn_dest_dir.display());
        }
    }

    let _ = Command::new("sc.exe")
        .args(["delete", DEFAULT_WINDOWS_SERVICE_NAME])
        .creation_flags(0x0800_0000)
        .status();

    let bin_path_arg = format!(
        "\"{}\" --service --config \"{}\" --socket \"{}\" --runtime-dir \"{}\" --ca-dir \"{}\"",
        daemon_dest.display(),
        config_path.display(),
        DEFAULT_SOCKET_PATH,
        DEFAULT_RUNTIME_DIR,
        DEFAULT_CA_DIR
    );
    let create_status = Command::new("sc.exe")
        .args([
            "create",
            DEFAULT_WINDOWS_SERVICE_NAME,
            &format!("binPath= {bin_path_arg}"),
            "start= auto",
            "DisplayName= BossVPN Daemon Service",
        ])
        .creation_flags(0x0800_0000)
        .status()
        .context("sc.exe create BossVPNService")?;
    if !create_status.success() {
        anyhow::bail!("创建 Windows 服务失败 (请以管理员身份运行): {create_status}");
    }

    let start_status = Command::new("sc.exe")
        .args(["start", DEFAULT_WINDOWS_SERVICE_NAME])
        .creation_flags(0x0800_0000)
        .status()
        .context("sc.exe start BossVPNService")?;
    if !start_status.success() {
        anyhow::bail!("启动 Windows 服务失败: {start_status}");
    }

    let ca_cert = Path::new(DEFAULT_CA_DIR).join("root.crt");
    for _ in 0..20 {
        if ca_cert.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if ca_cert.exists() {
        let _ = Command::new("certutil")
            .args(["-addstore", "-f", "Root"])
            .arg(&ca_cert)
            .creation_flags(0x0800_0000)
            .status();
    }

    println!("BossVPN Windows 服务安装并启动成功！");
    Ok(())
}

#[cfg(windows)]
pub fn uninstall_daemon() -> Result<()> {
    use bossvpn_core::{DEFAULT_HOSTS_FILE, DEFAULT_WINDOWS_SERVICE_NAME};
    use std::fs;
    use std::os::windows::process::CommandExt;

    let _ = Command::new("sc.exe")
        .args(["stop", DEFAULT_WINDOWS_SERVICE_NAME])
        .creation_flags(0x0800_0000)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(600));
    let _ = Command::new("sc.exe")
        .args(["delete", DEFAULT_WINDOWS_SERVICE_NAME])
        .creation_flags(0x0800_0000)
        .status();

    let _ = Command::new("certutil")
        .args(["-delstore", "Root", CA_COMMON_NAME])
        .creation_flags(0x0800_0000)
        .status();

    if let Ok(existing) = fs::read_to_string(DEFAULT_HOSTS_FILE) {
        let mut out = String::new();
        let mut skip = false;
        for line in existing.lines() {
            let t = line.trim();
            if t == HOSTS_BEGIN_MARKER {
                skip = true;
                continue;
            }
            if t == HOSTS_END_MARKER {
                skip = false;
                continue;
            }
            if !skip {
                out.push_str(line);
                out.push('\n');
            }
        }
        if let Ok(orig) = fs::read_to_string(HOSTS_ORIGINAL_PATH) {
            if !orig.trim().is_empty() {
                out.push_str(&orig);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        let _ = fs::write(DEFAULT_HOSTS_FILE, out);
        let _ = fs::remove_file(HOSTS_STATE_PATH);
        let _ = fs::remove_file(HOSTS_ORIGINAL_PATH);
        let _ = Command::new("ipconfig")
            .arg("/flushdns")
            .creation_flags(0x0800_0000)
            .status();
    }

    let _ = fs::remove_dir_all(DEFAULT_RUNTIME_DIR);
    let _ = fs::remove_dir_all(r"C:\Program Files\BossVPN");
    println!("BossVPN Windows 服务已卸载，hosts 与本地根证书已清理。");
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn detects_and_parses_legacy_boss_daemon_plist() {
        let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.legacy.bossvpn.daemon</string>
    <key>ProgramArguments</key>
    <array>
        <string>/usr/local/libexec/bossvpn/bossvpnd</string>
    </array>
</dict>
</plist>"#;
        assert_eq!(
            extract_plist_label(sample).as_deref(),
            Some("com.legacy.bossvpn.daemon")
        );
        assert!(is_legacy_boss_daemon_plist(
            "com.legacy.bossvpn.daemon.plist",
            sample,
            "com.bossvpn.daemon.plist"
        ));
        assert!(!is_legacy_boss_daemon_plist(
            "com.bossvpn.daemon.plist",
            sample,
            "com.bossvpn.daemon.plist"
        ));
        assert!(!is_legacy_boss_daemon_plist(
            "com.other.service.plist",
            "<plist><dict><key>Label</key><string>com.other.service</string></dict></plist>",
            "com.bossvpn.daemon.plist"
        ));
    }

    #[test]
    fn atomic_install_replaces_with_fresh_inode() {
        let dir = tempfile::tempdir().unwrap();
        let src1 = dir.path().join("src1");
        let src2 = dir.path().join("src2");
        let dest = dir.path().join("bossvpnd");
        fs::write(&src1, b"v1").unwrap();
        fs::write(&src2, b"v2").unwrap();

        install_file_atomic(&src1, &dest, 0o755).unwrap();
        let ino1 = fs::metadata(&dest).unwrap().ino();
        assert_eq!(fs::read(&dest).unwrap(), b"v1");

        install_file_atomic(&src2, &dest, 0o755).unwrap();
        let ino2 = fs::metadata(&dest).unwrap().ino();
        assert_eq!(fs::read(&dest).unwrap(), b"v2");
        assert_ne!(ino1, ino2, "atomic replace must create a fresh inode");
    }
}
