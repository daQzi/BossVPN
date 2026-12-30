#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/BossVPN.app"
VERSION="${VERSION:-0.2.3}"
ARCH="$(uname -m)"
ARCH_LABEL="Apple Silicon (arm64)"
if [ "$ARCH" = "x86_64" ]; then
    ARCH_LABEL="Intel (x86_64)"
fi
DMG_PATH="$DIST_DIR/BossVPN-${VERSION}-${ARCH}.dmg"

"$SCRIPT_DIR/build-app.sh"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

echo "==> Staging DMG contents..."
cp -R "$APP_DIR" "$STAGE_DIR/BossVPN.app"
ln -s /Applications "$STAGE_DIR/Applications"

{
cat <<HEADER
====================================================
BossVPN — 安装与配置指南 (macOS ${ARCH_LABEL})
====================================================
HEADER
cat <<'GUIDE'

无需安装 Homebrew、OpenVPN Connect、Caddy 或 SwiftBar！

一、安装步骤
1. 将 BossVPN.app 拖入右侧的 Applications（应用程序）文件夹。
2. 首次打开若 macOS 提示“已损坏 / 无法验证开发者”
   （因为本安装包未购买 Apple 付费公证证书），请打开终端执行：

       xattr -cr /Applications/BossVPN.app

   然后从「应用程序」重新打开 BossVPN。

二、首次初始化（仅需授权一次）
1. 首次启动会自动弹出「BossVPN 管理」窗口。
2. 点击「诊断 → 安装 / 重装服务」，输入本机开机密码授权。
   - 会自动安装后台守护进程和内置 OpenVPN 内核。
   - 会自动生成本地 HTTPS 根证书并加入系统信任。

三、选择连接模式
「概览」可选 OpenVPN 或 FRP VPN。切换前请先断开当前连接。旧版用户首次升级后，请在「诊断」点「安装 / 重装服务」。

使用 FRP VPN 时，请从管理员处核对客户端来源，选择包含 frp-connect、frpc 和 frp-vpn 的文件夹安装组件。
在概览页填写个人 FRP 账号和密码，点「登录并连接」。FRP 组件需另行提供，分流网段和 DNS 由 FRP 设置。
会话过期时重新登录。此模式不需要 .ovpn 文件。可以单独用「节点域名 → 导入规则」配置快捷导航。

使用 OpenVPN 时，按以下步骤配置：
1. 一键导入团队规则：
   - 打开「概览」或「节点域名」页，点击「导入规则」。
   - 选择管理员提供的规则 JSON 文件（如 bossvpn-rules.json）或直接粘贴，
     点击「确认导入并热生效」（不会覆盖你本机的账号密码和 .ovpn）。
2. 在「概览」页「配置文件与账号密码」卡片中填写个人 3 项信息：
   - ① 导入或粘贴你自己的 .ovpn 文件（含 <ca>、<cert>、<key>、<tls-crypt> 标签块）。
   - ② 填写你自己的 VPN 用户名。
   - ③ 填写你自己的 VPN 密码，点击「保存账号密码」。
     （密码仅保存在本机 macOS Keychain，不会写入明文文件。）
3. 点击「连接公司 VPN」，或在菜单栏右上角随时一键开关。

四、导出/分享团队规则
- 在「节点域名」页点击「导出规则」，可一键复制或保存为 .json 文件分享给同事；
  导出内容自动排除个人账号、密码与 .ovpn 证书。

五、如果同时使用 FlClash（TUN 模式）
请在 FlClash 中添加以下放行项（基础规则可在「系统诊断」页一键复制）：
1. DNS：fake-ip-filter 加入你的内部域名后缀（如 "+.example.internal"），开启 use-system-hosts: true
2. TUN：route-exclude-address 加入公司内网网段、VPN 虚拟网段与 VPN 网关 IP/32
3. 规则顶部加入内部域名及网段 DIRECT

六、完全卸载
在终端执行：
    sudo /usr/local/bin/bossvpn uninstall-daemon
    rm -rf /Applications/BossVPN.app
GUIDE
} > "$STAGE_DIR/同事安装与配置指南.txt"

echo "==> Creating compressed DMG: $DMG_PATH"
rm -f "$DMG_PATH"
hdiutil create -volname "BossVPN" -srcfolder "$STAGE_DIR" -ov -format UDZO "$DMG_PATH"

echo "==> Verifying DMG integrity..."
hdiutil verify "$DMG_PATH"

echo "DMG ready: $DMG_PATH"
ls -lh "$DMG_PATH"
