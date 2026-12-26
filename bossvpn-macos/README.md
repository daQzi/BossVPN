# BossVPN v2

原生 macOS 菜单栏软件（SwiftUI）+ 单一特权守护进程（Rust `bossvpnd`）+ 命令行工具（`bossvpn`），彻底取代 OpenVPN Connect、SwiftBar、Caddy、PF 与 bash 脚本。

> 仓库根目录中的旧版脚本（`bin/`、`caddy/`、`launchagents/`、`swiftbar/`、`install.sh`）完全保留未修改，随时可回滚。

## 目录结构

- `crates/bossvpn-core`：统一配置模型（`schemaVersion: 2`）、`${endpoint}` 变量展开、防回环校验、`.ovpn` 安全清洗与 OpenVPN 2.7 `data-ciphers` 兼容、CIDR 覆盖度检测、FlClash 直连规则生成。
- `crates/bossvpnd`：特权守护进程（直绑 `127.0.0.1:80` / `443` 流式 HTTP/HTTPS 反代、本地 Root CA + SNI 动态叶子证书、L4 TCP VIP 转发、受控 `/etc/hosts` 同步、OpenVPN CLI `--management` Socket 控制与 `utun` 热路由、Unix Socket IPC + `LOCAL_PEERCRED` 鉴权）。
- `crates/bossvpn-cli`：`bossvpn` CLI、`migrate-legacy` 无损迁移器、`install-daemon` / `uninstall-daemon`。
- `macos/BossVPNApp`：SwiftUI `MenuBarExtra` 菜单栏应用与 5 页管理面板（概览连接 / VPN 分流网段 / 节点与域名服务 / 实时日志 / 系统诊断）。
- `scripts/build-app.sh`：一键编译并封装 `dist/BossVPN.app`。

## 前置依赖

```bash
brew install openvpn
```

## 构建与迁移

```bash
cd v2
./scripts/build-app.sh
./dist/bossvpn migrate-legacy
```

`migrate-legacy` 只读取 `~/.config/company-network/` 并写入 `~/.config/bossvpn/`，不会改动旧配置。

## 正式切换（需管理员权限）

1. 先断开旧版 OpenVPN Connect 连接。
2. 安装并启动 `bossvpnd`（自动备份 `/etc/hosts` 与 `/etc/pf.conf`、停用旧版 Caddy LaunchAgent、卸载旧版 PF anchor、信任 `BossVPN Local CA`）：

```bash
mkdir -p ~/bin
install -m 755 dist/bossvpn ~/bin/bossvpn
sudo ~/bin/bossvpn install-daemon --binary "$(pwd)/dist/bossvpnd"
```

3. 安装并启动菜单栏应用：

```bash
cp -R dist/BossVPN.app /Applications/BossVPN.app
open /Applications/BossVPN.app
```

4. 在「概览连接」填写一次 VPN 密码（存入 macOS Keychain），或使用 CLI：

```bash
bossvpn on --save-keychain
bossvpn status
bossvpn doctor
```

## 日常常用命令

```bash
bossvpn status
bossvpn on
bossvpn off
bossvpn doctor
bossvpn flclash-rules

# 修改公共节点 IP（秒级热生效）
bossvpn endpoints set vpn-gw 10.10.1.11

# 新增内网主机域名（自动写 /etc/hosts 并刷新 DNS）
bossvpn hosts add mysql-dev.company.local --local 10.10.2.30 --vpn 10.10.2.30

# 动态追加 VPN 分流网段（已连接时直接热下发至 utun）
bossvpn vpn-routes add 10.10.88.0/24 --note "测试环境"
```

## 回滚到旧版

```bash
sudo ~/bin/bossvpn uninstall-daemon
# 然后回到仓库根目录重新执行旧版安装：
cd ..
./install.sh
sudo ~/bin/company-network-system install ~/.config/company-network/config.json
```
