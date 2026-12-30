# BossVPN v2

原生 macOS 菜单栏软件（SwiftUI）+ 单一特权守护进程（Rust `bossvpnd`）+ 命令行工具（`bossvpn`），彻底取代 OpenVPN Connect、SwiftBar、Caddy、PF 与 bash 脚本。

> 仓库根目录中的旧版脚本（`bin/`、`caddy/`、`launchagents/`、`swiftbar/`、`install.sh`）完全保留未修改，随时可回滚。

## 连接模式

在「概览」选择 **OpenVPN** 或 **FRP VPN**。一次只能运行一条隧道。切换前先断开，等当前客户端退出并还原路由。升级旧版请先在「诊断」中安装 / 重装服务。

- OpenVPN 继续使用原有 `.ovpn`、Keychain 和自定义网段。
- FRP VPN 使用独立的系统隧道。向管理员确认 macOS 客户端来源后，选择包含 `frp-connect`、`frpc` 和 `frp-vpn` 的文件夹，点击安装组件。应用不分发这些程序。
- 在概览右上角选择「FRP VPN」，填写 FRP 个人账号与密码，点击「登录并连接」。密码通过标准输入传给本机登录组件。会话有效时可以直接连接，过期后重新登录。默认验证服务器证书，请优先向管理员获取可信证书。
- FRP 负责安装和还原自己的路由与 DNS。原有的服务与主机别名使用团队规则中的 VPN 目标，固定 Hosts 仍优先于 DNS。OpenVPN 的自定义网段不会添加到 FRP。
- 连接后可在「诊断 → 快捷导航」点击「检测地址」。检测只发送不带登录凭据的 HTTP HEAD 请求，不跟随跳转。实际 Git、SSH、Maven 权限需分别验证。

FRP 组件安装在 `/Library/Application Support/BossVPN/frp`。守护服务只从此目录启动客户端，不接受团队规则指定可执行路径。macOS 客户端自行管理 `~/Library/Application Support/frp-connect/session.json`。BossVPN 仅检查文件是否存在、非空且可用。卸载守护服务会移除组件。

当前 Mac 包的快捷启动命令使用固定网卡名 `frpvpn`，在 macOS 上可能导致系统隧道退出。BossVPN 先运行 `frp-connect connect --local-port`，等客户端报告本机临时 SOCKS5 端口后，再用 `frp-vpn -tun utunN -socks 127.0.0.1:端口` 创建系统隧道。后台自动选择空闲网卡，按需创建系统域名解析目录 `/private/etc/resolver`。两组件在同一进程组中，网卡就绪后才切换线路。断开时等待两者退出和路由清理完成。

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
