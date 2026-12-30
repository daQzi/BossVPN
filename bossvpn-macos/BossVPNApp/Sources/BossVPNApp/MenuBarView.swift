import AppKit
import BossVPNCore
import SwiftUI

struct MenuBarView: View {
    @Bindable var store: AppStore
    var onDismiss: () -> Void
    var onOpenMainWindow: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Bare header
            HStack(alignment: .firstTextBaseline) {
                Text("BossVPN")
                    .font(JF.Typography.sectionHead)
                    .foregroundStyle(JF.Palette.ink)
                Spacer()
                Text(store.isConnectedToDaemon ? (store.snapshot.activeRoute == .vpn ? "公司内网" : "本地线路") : "离线")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
            }

            VPNModeView(store: store)

            // Compact status card (Amber only when offline or local proxy is down, Teal otherwise)
            let isAlert = !store.isConnectedToDaemon || (store.snapshot.status == .degraded && !store.snapshot.proxyHttpListening)
            let cardFamily: JF.JewelFamily = isAlert ? .amber : .teal
            ZStack(alignment: .leading) {
                RoundedRectangle(cornerRadius: JF.Radius.chip, style: .continuous)
                    .fill(cardFamily.gradient)
                JewelEtchPattern(family: cardFamily)
                    .clipShape(RoundedRectangle(cornerRadius: JF.Radius.chip, style: .continuous))

                VStack(alignment: .leading, spacing: 8) {
                    Text(store.statusLabel)
                        .font(JF.Typography.rowTitle)
                        .foregroundStyle(JF.Palette.ink)

                    if store.snapshot.frpActive == true {
                        Text(store.snapshot.status == .vpnReady ? "FRP 系统分流已启用" : "FRP 正在切换线路")
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.onJewelCaption)
                    } else if store.snapshot.status == .vpnReady {
                        HStack(spacing: 12) {
                            Text(store.snapshot.tunnelIp ?? "-")
                                .font(JF.Typography.mono)
                                .foregroundStyle(JF.Palette.ink)
                            Spacer()
                            Text("↓ \(ByteFormatter.formatRate(store.snapshot.rateInBps))  ↑ \(ByteFormatter.formatRate(store.snapshot.rateOutBps))")
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(JF.Palette.onJewelCaption)
                                .monospacedDigit()
                        }
                    } else if store.isConnectedToDaemon {
                        Text("80 / 443 本地代理运行中")
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.onJewelCaption)
                    } else {
                        Text("点击下方按钮完成一次授权安装")
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.onJewelCaption)
                    }
                }
                .padding(16)
            }
            .frame(maxWidth: .infinity)

            if let err = store.snapshot.lastError, !err.isEmpty, store.isConnectedToDaemon {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(alignment: .top, spacing: 8) {
                        Image(systemName: "exclamationmark.circle")
                            .foregroundStyle(JF.Palette.amberGold)
                        Text(err)
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.secondary)
                            .lineLimit(3)
                    }
                    if err.contains("凭据") || err.contains("Keychain") || err.contains("密码") {
                        SelectorChip(title: "去填写账号密码", isSelected: true) {
                            onOpenMainWindow()
                        }
                    }
                }
            }

            if store.vpnMode == .openVPN && !store.snapshot.uncoveredTargets.isEmpty {
                Button {
                    onOpenMainWindow()
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "exclamationmark.triangle")
                            .foregroundStyle(JF.Palette.amberGold)
                        Text("发现 \(store.snapshot.uncoveredTargets.count) 个内网 IP 未覆盖")
                            .font(JF.Typography.caption.weight(.semibold))
                            .foregroundStyle(JF.Palette.ink)
                        Spacer()
                        Image(systemName: "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(JF.Palette.onJewelCaption)
                    }
                    .padding(.horizontal, 14)
                    .frame(height: 40)
                    .background(
                        RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                            .fill(JF.JewelFamily.amber.gradient)
                    )
                }
                .buttonStyle(JewelPressStyle())
            }

            // Primary action pill (sole bright element)
            if !store.isConnectedToDaemon {
                PrimaryPillButton(
                    title: store.isInstallingDaemon ? "正在安装服务…" : "一键安装系统服务",
                    systemImage: "checkmark.shield",
                    isLoading: store.isInstallingDaemon,
                    height: 44
                ) {
                    onDismiss()
                    Task { await store.installDaemonWithAdminPrompt() }
                }
            } else if store.vpnMode == .frp && store.snapshot.runningMode == nil &&
                        (!store.hasFrpSession || store.snapshot.lastError != nil || !store.frpInstalled) {
                PrimaryPillButton(title: "打开 FRP 登录", systemImage: "person.circle", height: 44) {
                    store.selectedTab = .overview
                    onOpenMainWindow()
                }
            } else if store.snapshot.runningMode != nil {
                WellPillButton(
                    title: store.snapshot.status == .connecting ? "取消连接" : "断开 \(store.vpnMode.rawValue)",
                    isDestructive: true,
                    disabled: store.isBusy,
                    height: 44
                ) {
                    onDismiss()
                    Task { await store.disconnect() }
                }
            } else {
                PrimaryPillButton(
                    title: "连接 \(store.vpnMode.rawValue)",
                    systemImage: "lock.shield",
                    isLoading: store.snapshot.status == .connecting || store.isBusy,
                    height: 44
                ) {
                    onDismiss()
                    Task {
                        let started = await store.connect()
                        if !started {
                            onOpenMainWindow()
                        }
                    }
                }
            }

            // Quick open links (automatically filtered & dual-URL switched by VPN mode)
            let quickLinks = Array(store.config.visibleQuickLinks(for: store.snapshot.activeRoute).prefix(6))
            if !quickLinks.isEmpty {
                Rectangle()
                    .fill(JF.Palette.hairline)
                    .frame(height: 1)

                VStack(alignment: .leading, spacing: 6) {
                    ForEach(quickLinks) { link in
                        if let url = store.config.resolvedQuickLinkURL(link, mode: store.snapshot.activeRoute) {
                            let fam = JF.JewelFamily(rawValue: link.family) ?? .violet
                            Button {
                                onDismiss()
                                NSWorkspace.shared.open(url)
                            } label: {
                                HStack(spacing: 10) {
                                    JewelSwatch(
                                        family: fam,
                                        systemImage: link.icon,
                                        size: 30
                                    )
                                    Text(link.name)
                                        .font(JF.Typography.body.weight(.medium))
                                        .foregroundStyle(JF.Palette.ink)
                                    Spacer()
                                    Text(url.host ?? url.absoluteString)
                                        .font(JF.Typography.caption)
                                        .foregroundStyle(JF.Palette.tertiary)
                                        .lineLimit(1)
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .padding(.vertical, 2)
                        }
                    }
                }
            }

            Rectangle()
                .fill(JF.Palette.hairline)
                .frame(height: 1)

            HStack {
                Button {
                    onOpenMainWindow()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "slider.horizontal.3")
                        Text("打开管理面板")
                    }
                    .font(JF.Typography.caption.weight(.medium))
                    .foregroundStyle(JF.Palette.ink)
                }
                .buttonStyle(.plain)

                Spacer()

                Button("彻底退出") {
                    onDismiss()
                    NSApp.terminate(nil)
                }
                .buttonStyle(.plain)
                .font(JF.Typography.caption)
                .foregroundStyle(JF.Palette.tertiary)
            }
        }
        .padding(16)
        .frame(width: 320)
        .background(JF.Palette.stage)
    }
}
