# BossVPN

跨平台企业内网一体化连接与固定域名分流工具，包含 **macOS 原生版** 与 **Windows 桌面版**，共用同一套跨平台 Rust 核心与守护进程（[core](core/)），界面遵循 [DESIGN.md](DESIGN.md)（**Jewel Facet** 暗色设计规范）。

> 本开源仓库不含任何公司内网 IP、域名或个人凭据。团队管理员导出 `bossvpn-rules.json` 后，同事只需一键导入规则文件，并填写自己的 `.ovpn`、用户名与密码即可开箱即用。

## 仓库目录

| 目录 | 说明 |
| --- | --- |
| [core/](core/) | 跨平台 Rust Workspace：`bossvpn-core`（统一配置/变量展开/路由覆盖/OpenVPN 清洗/IPC）、`bossvpnd`（特权守护进程：80/443 流式反代、本地 Root CA、L4 TCP 转发、hosts 同步、OpenVPN CLI 控制）、`bossvpn-cli`（命令行、迁移与系统安装器） |
| [bossvpn-macos/](bossvpn-macos/) | macOS 原生版（SwiftUI + `MenuBarExtra` + Dock 常驻），支持一键构建 `BossVPN.app` 与自包含 `BossVPN-*-arm64.dmg` |
| [bossvpn-windows/](bossvpn-windows/) | Windows 桌面版（Tauri v2 + React/TypeScript Jewel Facet + 系统托盘），支持 Windows Service、Named Pipe IPC、Credential Manager、WinTUN OpenVPN 与 NSIS 安装包 |
| [DESIGN.md](DESIGN.md) | 统一视觉设计规范（Jewel Facet） |
| [.github/workflows/](.github/workflows/) | GitHub Actions 自动构建与 Release 发布（macOS Apple Silicon `.dmg` + Windows x64 `setup.exe`） |

## 团队规则一键导入 / 导出

- **导出**：管理员在 **「节点域名 → 导出规则」** 一键复制 JSON 或保存 `bossvpn-rules.json`（自动剥离个人账号、密码与 `.ovpn` 路径）。
- **导入**：同事在 **「概览 → 导入规则」** 或 **「节点域名 → 导入规则」** 选择 JSON 文件或粘贴文本，支持「覆盖团队规则 / 增量合并」，**绝不会覆盖本机 `.ovpn`、用户名或系统凭据密码**。

## 常用构建入口

- **Core 测试**：
  ```bash
  cd core && cargo test --workspace
  ```
- **macOS 打包 DMG**：
  ```bash
  cd bossvpn-macos && ./scripts/build-dmg.sh
  ```
- **Windows 构建安装包**（在 Windows 或 GitHub Actions 运行）：
  ```powershell
  cd bossvpn-windows
  .\scripts\build-windows.ps1
  ```
