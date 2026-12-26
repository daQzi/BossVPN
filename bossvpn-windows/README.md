# BossVPN Windows 客户端

与 macOS 原生版共享同一套 `core/` Rust 核心（`bossvpn-core` / `bossvpnd` / `bossvpn-cli`），采用相同的 **Jewel Facet** 深色视觉体系（详见根目录 `DESIGN.md`），并通过 **Tauri v2 + React/TypeScript + Windows Service + Named Pipe IPC** 实现。

## 架构对照

| 模块 | macOS (`bossvpn-macos/`) | Windows (`bossvpn-windows/`) |
| --- | --- | --- |
| 桌面 UI | SwiftUI 原生 App | Tauri v2 + React 19 + TypeScript (WebView2) |
| 系统托盘 | MenuBarExtra（关闭窗口仍驻留） | System Tray（关闭窗口最小化到托盘，托盘右键可连接/断开/彻底退出） |
| 后台特权服务 | LaunchDaemon (`bossvpnd`) | Windows Service `BossVPNService` (`bossvpnd.exe --service`) |
| 进程通信 IPC | Unix Socket (`/var/run/bossvpn.sock`) | Named Pipe (`\\.\pipe\bossvpn-daemon`) |
| 凭据保存 | macOS Keychain | Windows Credential Manager (`CredReadW` / `CredWriteW`) |
| OpenVPN 驱动 | 自包含 OpenVPN 2.7 + utun | OpenVPN (`windows-driver wintun`) + 本地 TCP 127.0.0.1 管理口 |
| Hosts / 根证书 | `/etc/hosts` + System Keychain | `C:\Windows\System32\drivers\etc\hosts` + `certutil Root` |
| 用户配置目录 | `~/.config/bossvpn/` | `%APPDATA%\BossVPN\` |
| 分发安装包 | `BossVPN-0.2.0-arm64.dmg` | NSIS 安装包 (`BossVPN_0.2.0_x64-setup.exe`) |

## 同事使用说明

1. 双击运行 `BossVPN_0.2.0_x64-setup.exe` 完成安装（需要管理员权限）。
2. 首次启动后，若提示守护服务未安装，点击界面中的 **「安装 / 重装服务」** 并确认 UAC 提权弹窗（会自动注册 `BossVPNService`、安装本地 HTTPS 根证书并同步 Hosts）。
3. 在 **「概览」** 页完成个人配置：
   - **导入 / 粘贴 `.ovpn`**：支持文件选择或直接粘贴公司 OpenVPN 配置；
   - **用户名与密码**：保存至 Windows 凭据管理器，不写入明文配置文件；
   - **快捷导航**：支持配置 `始终显示`、`仅 VPN`、`仅本地` 的双地址快捷入口（右键可编辑或删除）。
4. 在 **「分流网段」**、**「节点域名」** 页按需维护内网网段、域名别名与变量，保存后热生效。
5. 在 **「诊断」** 页可查看系统检测项、复制 FlClash 分流规则，或查看/打开 Maven `settings.xml`。

### 卸载服务

在管理员 PowerShell 中运行：

```powershell
"C:\Program Files\BossVPN\bossvpn.exe" uninstall-daemon
```

## 本地构建（Windows 环境）

前置依赖：
- Node.js 20+
- Rust stable（MSVC 工具链）
- Visual Studio C++ Build Tools + WebView2（Windows 10/11 通常已自带）
- 可选：OpenVPN 2.6+（如存在于 `C:\Program Files\OpenVPN\bin`，构建脚本会自动打包 `openvpn.exe` 与所需 DLL / `wintun.dll`）

执行打包：

```powershell
.\bossvpn-windows\scripts\build-windows.ps1
```

产物输出在 `bossvpn-windows\dist\`。

## GitHub Actions 云端打包

仓库根目录已提供 [.github/workflows/build-windows.yml](../.github/workflows/build-windows.yml)，在 `windows-latest` runner 上自动完成 Rust 守护进程、OpenVPN 依赖收集及 NSIS 安装包构建，并上传 `BossVPN-windows-x64-setup` Artifact。
