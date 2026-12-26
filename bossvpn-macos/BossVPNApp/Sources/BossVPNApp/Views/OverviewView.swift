import AppKit
import BossVPNCore
import SwiftUI
import UniformTypeIdentifiers

struct OverviewView: View {
    @Bindable var store: AppStore
    var onOpenTab: (MainTab) -> Void
    var onOpenServicesSubTab: (ServicesSubTab) -> Void

    @State private var username: String = ""
    @State private var password: String = ""
    @State private var hasStoredPassword: Bool = false
    @State private var overrideEnabled: Bool = false
    @State private var overrideHost: String = ""
    @State private var overridePort: String = "19797"
    @State private var overrideProto: String = "udp"
    @State private var connectTimeout: String = "30"
    @State private var disconnectTimeout: String = "15"
    @State private var showingImporter: Bool = false
    @State private var showingPasteSheet: Bool = false
    @State private var showingRulesImportSheet: Bool = false
    @State private var showAllQuickLinks: Bool = false
    @State private var quickLinkSheet: QuickLinkSheet?

    private var headlineText: String {
        if !store.isConnectedToDaemon {
            return "服务未启动"
        }
        switch store.snapshot.status {
        case .vpnReady: return "已连接公司 VPN"
        case .localReady: return "未连接"
        case .connecting: return "正在连接 VPN…"
        case .reconnecting: return "正在重连 VPN…"
        case .disconnecting: return "正在断开 VPN…"
        case .degraded: return store.snapshot.proxyHttpListening ? "未连接" : "本地代理未就绪"
        }
    }

    private var vpnTileSubtitle: String {
        if !store.isConnectedToDaemon {
            return "服务未启动"
        }
        switch store.snapshot.status {
        case .vpnReady:
            return "\(store.snapshot.tunnelIp ?? "已连接") · 查看日志"
        case .connecting, .reconnecting:
            return "正在连接 · 查看日志"
        case .disconnecting:
            return "正在断开 · 查看日志"
        case .localReady, .degraded:
            return "未连接 · 查看日志"
        }
    }

    private var vpnTileBadge: String {
        if !store.isConnectedToDaemon {
            return "离线"
        }
        switch store.snapshot.status {
        case .vpnReady: return "已连接"
        case .connecting, .reconnecting: return "连接中"
        case .disconnecting: return "断开中"
        case .localReady, .degraded: return "未连接"
        }
    }

    private var subtitleText: String {
        if !store.isConnectedToDaemon {
            return "一键安装系统服务，无需 Homebrew 或 OpenVPN Connect"
        }
        if store.snapshot.status == .vpnReady {
            let ip = store.snapshot.tunnelIp ?? "-"
            let iface = store.snapshot.utunInterface ?? "utun"
            return "虚拟 IP \(ip) · 网卡 \(iface) · ↓ \(ByteFormatter.formatRate(store.snapshot.rateInBps)) ↑ \(ByteFormatter.formatRate(store.snapshot.rateOutBps))"
        }
        let httpState = store.snapshot.proxyHttpListening ? "HTTP 80" : "HTTP 离线"
        let httpsState = store.snapshot.proxyHttpsListening ? "HTTPS 443" : "HTTPS 离线"
        let hostsState = store.snapshot.hostsSynced ? "Hosts 已同步" : "Hosts 待同步"
        return "\(httpState) · \(httpsState) · \(hostsState)"
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                // Bare header bar
                HStack(alignment: .center) {
                    HStack(spacing: 8) {
                        JewelSwatch(family: .teal, systemImage: "shield.fill", size: 26)
                        Text("BossVPN")
                            .font(JF.Typography.rowTitle)
                            .foregroundStyle(JF.Palette.ink)
                    }
                    Spacer()
                    Text("Daemon v\(store.snapshot.daemonVersion)")
                        .font(JF.Typography.meta)
                        .foregroundStyle(JF.Palette.tertiary)
                        .monospacedDigit()
                    Button {
                        Task { await store.refreshAll() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 16, weight: .regular))
                            .foregroundStyle(JF.Palette.ink)
                            .frame(width: 32, height: 32)
                    }
                    .buttonStyle(.plain)
                }

                // Editorial serif Display headline + sole explicit VPN toggle capsule
                HStack(alignment: .center, spacing: 16) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(headlineText)
                            .font(JF.Typography.display)
                            .foregroundStyle(JF.Palette.ink)
                            .lineLimit(2)
                        Text(subtitleText)
                            .font(JF.Typography.body)
                            .foregroundStyle(JF.Palette.secondary)
                            .monospacedDigit()
                        if store.isConnectedToDaemon,
                           store.snapshot.status == .degraded,
                           let err = store.snapshot.lastError,
                           !err.isEmpty {
                            HStack(alignment: .top, spacing: 6) {
                                Image(systemName: "exclamationmark.circle")
                                    .font(.system(size: 12.5))
                                    .foregroundStyle(JF.Palette.amberGold)
                                Text("上次连接未完成：\(err)")
                                    .font(JF.Typography.caption)
                                    .foregroundStyle(JF.Palette.secondary)
                                    .lineLimit(2)
                            }
                            .padding(.top, 2)
                        }
                    }
                    Spacer(minLength: 12)
                    if store.isConnectedToDaemon {
                        if store.snapshot.status == .vpnReady || store.snapshot.status == .reconnecting {
                            WellPillButton(
                                title: "断开公司 VPN",
                                isDestructive: true,
                                disabled: store.isBusy,
                                height: 44
                            ) {
                                Task { await store.disconnect() }
                            }
                            .frame(width: 176)
                        } else {
                            PrimaryPillButton(
                                title: store.snapshot.status == .connecting ? "连接中…" : "连接公司 VPN",
                                systemImage: "lock.shield",
                                isLoading: store.snapshot.status == .connecting || store.isBusy,
                                height: 44
                            ) {
                                Task { await store.connect() }
                            }
                            .frame(width: 176)
                        }
                    }
                }

                // Onboarding Amber plate when daemon offline
                if !store.isConnectedToDaemon {
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: JF.Radius.stageCard, style: .continuous)
                            .fill(JF.JewelFamily.amber.gradient)
                        HStack(spacing: 16) {
                            Image(systemName: "shield.lefthalf.filled")
                                .font(.system(size: 26))
                                .foregroundStyle(JF.Palette.amberGold)
                            VStack(alignment: .leading, spacing: 4) {
                                Text("首次使用引导")
                                    .font(JF.Typography.sectionHead)
                                    .foregroundStyle(JF.Palette.ink)
                                Text("授权一次即可安装守护进程、内置 OpenVPN 内核、默认公司路由模板及本地 HTTPS 根证书。")
                                    .font(JF.Typography.body)
                                    .foregroundStyle(JF.Palette.onJewelCaption)
                                    .lineLimit(2)
                            }
                            Spacer(minLength: 12)
                            PrimaryPillButton(
                                title: store.isInstallingDaemon ? "安装中…" : "一键安装服务",
                                isLoading: store.isInstallingDaemon,
                                height: 44
                            ) {
                                Task { await store.installDaemonWithAdminPrompt() }
                            }
                            .frame(width: 168)
                        }
                        .padding(20)
                    }
                }

                // Smart VPN-aware Quick Navigation row
                VStack(alignment: .leading, spacing: 10) {
                    let isVpn = store.snapshot.activeRoute == .vpn
                    let allLinks = store.config.effectiveQuickLinks()
                    let visibleLinks = store.config.visibleQuickLinks(
                        for: store.snapshot.activeRoute,
                        includeAll: showAllQuickLinks
                    )

                    HStack(spacing: 8) {
                        Text("快捷导航")
                            .font(JF.Typography.caption.weight(.semibold))
                            .foregroundStyle(JF.Palette.ink)
                        Text(isVpn ? "VPN 模式 · \(store.config.visibleQuickLinks(for: .vpn).count)/\(allLinks.count)" : "本地模式 · \(store.config.visibleQuickLinks(for: .local).count)/\(allLinks.count)")
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.tertiary)
                            .monospacedDigit()
                        Spacer()
                        SelectorChip(
                            title: showAllQuickLinks ? "显示全部" : "仅当前模式",
                            isSelected: showAllQuickLinks
                        ) {
                            withAnimation(.easeInOut(duration: 0.14)) {
                                showAllQuickLinks.toggle()
                            }
                        }
                        SelectorChip(
                            title: "新增导航",
                            systemImage: "plus",
                            isSelected: true,
                            disabled: !store.isConnectedToDaemon
                        ) {
                            quickLinkSheet = .add
                        }
                    }

                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: JF.Space.chipGap) {
                            ForEach(visibleLinks) { link in
                                let fam = JF.JewelFamily(rawValue: link.family) ?? .violet
                                let activeForMode: Bool = {
                                    switch link.visibility {
                                    case .always: return true
                                    case .vpnOnly: return isVpn
                                    case .localOnly: return !isVpn
                                    }
                                }()
                                let badge: String? = {
                                    switch link.visibility {
                                    case .always:
                                        return (link.vpnUrl?.isEmpty == false) ? "双址" : nil
                                    case .vpnOnly:
                                        return "VPN"
                                    case .localOnly:
                                        return "本地"
                                    }
                                }()

                                RecentChip(
                                    family: fam,
                                    systemImage: link.icon,
                                    label: link.name,
                                    modeBadge: badge,
                                    dimmed: showAllQuickLinks && !activeForMode
                                ) {
                                    if let url = store.config.resolvedQuickLinkURL(link, mode: store.snapshot.activeRoute) {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                                .contextMenu {
                                    Button("打开地址") {
                                        if let url = store.config.resolvedQuickLinkURL(link, mode: store.snapshot.activeRoute) {
                                            NSWorkspace.shared.open(url)
                                        }
                                    }
                                    Button("复制当前地址") {
                                        if let url = store.config.resolvedQuickLinkURL(link, mode: store.snapshot.activeRoute) {
                                            store.copyToClipboard(url.absoluteString, label: link.name)
                                        }
                                    }
                                    Divider()
                                    Button("编辑导航") {
                                        quickLinkSheet = .edit(link)
                                    }
                                    Button("删除", role: .destructive) {
                                        var updated = store.config
                                        if updated.quickLinks.isEmpty {
                                            updated.quickLinks = updated.effectiveQuickLinks()
                                        }
                                        updated.quickLinks.removeAll { $0.id == link.id }
                                        Task { _ = await store.saveConfig(updated) }
                                    }
                                }
                            }

                            if store.config.activeProfile()?.ovpnPath.isEmpty ?? true {
                                RecentChip(
                                    family: .amber,
                                    systemImage: "doc.badge.plus",
                                    label: "导入 .ovpn"
                                ) {
                                    if store.isConnectedToDaemon {
                                        showingImporter = true
                                    }
                                }
                            }

                            if !store.snapshot.uncoveredTargets.isEmpty {
                                RecentChip(
                                    family: .amber,
                                    systemImage: "exclamationmark.triangle",
                                    label: "\(store.snapshot.uncoveredTargets.count) 个未覆盖"
                                ) {
                                    onOpenTab(.vpnRoutes)
                                }
                            }
                        }
                    }
                }

                // Signature 2x2 Jewel Facet Tile Wall
                LazyVGrid(
                    columns: [
                        GridItem(.flexible(), spacing: JF.Space.tileGap),
                        GridItem(.flexible(), spacing: JF.Space.tileGap),
                    ],
                    spacing: JF.Space.tileGap
                ) {
                    FacetTile(
                        family: .teal,
                        title: "VPN 隧道",
                        subtitle: vpnTileSubtitle,
                        badgeText: vpnTileBadge
                    ) {
                        onOpenTab(.logs)
                    }

                    FacetTile(
                        family: .violet,
                        title: "服务路由",
                        subtitle: "\(store.config.services.count) 个服务 · \(store.config.endpoints.count) 个节点"
                    ) {
                        onOpenServicesSubTab(.httpServices)
                    }

                    FacetTile(
                        family: .plum,
                        title: "内网域名",
                        subtitle: "\(store.config.hostAliases.count) 个主机别名"
                    ) {
                        onOpenServicesSubTab(.hostAliases)
                    }

                    FacetTile(
                        family: .navy,
                        title: "分流网段",
                        subtitle: "\(store.snapshot.effectiveVpnRoutes.count) 条生效网段",
                        badgeText: store.snapshot.uncoveredTargets.isEmpty ? nil : "\(store.snapshot.uncoveredTargets.count) 项待补"
                    ) {
                        onOpenTab(.vpnRoutes)
                    }
                }

                // Credentials & .ovpn configuration plate
                JewelPlate {
                    VStack(alignment: .leading, spacing: 16) {
                        JewelSectionHeader(
                            family: .teal,
                            title: "配置文件与账号密码",
                            countText: hasStoredPassword ? "已存入 Keychain" : "未存密码"
                        )

                        HStack(spacing: 10) {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(store.config.activeProfile()?.name ?? "公司内网 (OpenVPN)")
                                    .font(JF.Typography.rowTitle)
                                    .foregroundStyle(JF.Palette.ink)
                                if let path = store.config.activeProfile()?.ovpnPath, !path.isEmpty {
                                    Text(path)
                                        .font(JF.Typography.mono)
                                        .foregroundStyle(JF.Palette.tertiary)
                                        .lineLimit(1)
                                        .textSelection(.enabled)
                                } else {
                                    Text("尚未导入包含 <ca>、<cert>、<key>、<tls-crypt> 标签块的 .ovpn 文件")
                                        .font(JF.Typography.caption)
                                        .foregroundStyle(JF.Palette.amberGold)
                                }
                            }
                            Spacer()
                            SelectorChip(
                                title: "导入规则",
                                systemImage: "square.and.arrow.down",
                                disabled: !store.isConnectedToDaemon
                            ) {
                                showingRulesImportSheet = true
                            }
                            SelectorChip(
                                title: "粘贴 .ovpn",
                                systemImage: "doc.on.clipboard",
                                disabled: !store.isConnectedToDaemon
                            ) {
                                showingPasteSheet = true
                            }
                            SelectorChip(
                                title: "导入文件",
                                systemImage: "doc.badge.plus",
                                isSelected: store.config.activeProfile()?.ovpnPath.isEmpty ?? true,
                                disabled: !store.isConnectedToDaemon
                            ) {
                                showingImporter = true
                            }
                        }

                        Rectangle()
                            .fill(JF.Palette.hairline)
                            .frame(height: 1)

                        HStack(spacing: 14) {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("用户名")
                                    .font(JF.Typography.caption)
                                    .foregroundStyle(JF.Palette.secondary)
                                JewelTextField(placeholder: "公司 VPN 用户名", text: $username)
                            }
                            VStack(alignment: .leading, spacing: 6) {
                                Text("密码（Keychain 安全托管）")
                                    .font(JF.Typography.caption)
                                    .foregroundStyle(JF.Palette.secondary)
                                JewelSecureField(
                                    placeholder: hasStoredPassword ? "留空保持已存密码不变" : "输入公司 VPN 密码",
                                    text: $password
                                )
                            }
                        }

                        HStack {
                            Text("密码仅存本机 Keychain，连接时内存传递，不落盘。")
                                .font(JF.Typography.caption)
                                .foregroundStyle(JF.Palette.tertiary)
                            Spacer()
                            SelectorChip(
                                title: "保存账号密码",
                                isSelected: true,
                                disabled: !store.isConnectedToDaemon
                            ) {
                                saveCredentialsAndProfile()
                            }
                        }
                    }
                }

                // Remote override & timeout plate
                JewelPlate {
                    VStack(alignment: .leading, spacing: 14) {
                        JewelSectionHeader(
                            family: .navy,
                            title: "服务端入口覆盖与超时"
                        )

                        Toggle(isOn: $overrideEnabled) {
                            Text("覆盖 .ovpn 中的 remote 公网地址与端口")
                                .font(JF.Typography.body)
                                .foregroundStyle(JF.Palette.ink)
                        }
                        .toggleStyle(.switch)

                        if overrideEnabled {
                            HStack(spacing: 10) {
                                JewelTextField(placeholder: "IP 或域名 (例如 203.0.113.10)", text: $overrideHost, monospaced: true)
                                JewelTextField(placeholder: "端口", text: $overridePort, monospaced: true)
                                    .frame(width: 96)
                                HStack(spacing: 6) {
                                    SelectorChip(title: "UDP", isSelected: overrideProto == "udp") {
                                        overrideProto = "udp"
                                    }
                                    SelectorChip(title: "TCP", isSelected: overrideProto == "tcp") {
                                        overrideProto = "tcp"
                                    }
                                }
                            }
                        }

                        HStack(spacing: 14) {
                            HStack(spacing: 8) {
                                Text("连接超时(秒)")
                                    .font(JF.Typography.caption)
                                    .foregroundStyle(JF.Palette.secondary)
                                JewelTextField(placeholder: "30", text: $connectTimeout, monospaced: true)
                                    .frame(width: 72)
                            }
                            HStack(spacing: 8) {
                                Text("断开超时(秒)")
                                    .font(JF.Typography.caption)
                                    .foregroundStyle(JF.Palette.secondary)
                                JewelTextField(placeholder: "15", text: $disconnectTimeout, monospaced: true)
                                    .frame(width: 72)
                            }
                            Spacer()
                            SelectorChip(
                                title: "保存连接设置",
                                disabled: !store.isConnectedToDaemon
                            ) {
                                saveCredentialsAndProfile()
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, JF.Space.margin)
            .padding(.top, 20)
            .padding(.bottom, 104)
        }
        .background(JF.Palette.stage)
        .onAppear { syncFields() }
        .onChange(of: store.config) { _, _ in syncFields() }
        .sheet(item: $quickLinkSheet) { sheet in
            let existingLink: QuickLink? = {
                switch sheet {
                case .add: return nil
                case .edit(let link): return link
                }
            }()
            QuickLinkEditorSheet(
                existing: existingLink,
                endpoints: store.config.endpoints
            ) { saved in
                var updated = store.config
                if updated.quickLinks.isEmpty {
                    updated.quickLinks = updated.effectiveQuickLinks()
                }
                if let idx = updated.quickLinks.firstIndex(where: { $0.id == saved.id }) {
                    updated.quickLinks[idx] = saved
                } else {
                    updated.quickLinks.append(saved)
                }
                Task { _ = await store.saveConfig(updated) }
            }
            .preferredColorScheme(.dark)
        }
        .sheet(isPresented: $showingRulesImportSheet) {
            RulesImportSheet(store: store)
                .preferredColorScheme(.dark)
        }
        .sheet(isPresented: $showingPasteSheet) {
            OvpnPasteSheet(initialUsername: username) { content, pastedUser, pastedPass in
                Task {
                    let profileId = store.config.activeProfile()?.id ?? "company-ovpn"
                    let service = store.config.activeProfile()?.keychainService ?? KeychainHelper.defaultService
                    let cleanUser = pastedUser.trimmingCharacters(in: .whitespaces)
                    if !pastedPass.isEmpty && !cleanUser.isEmpty {
                        let acc = KeychainHelper.accountName(profileId: profileId, username: cleanUser)
                        KeychainHelper.savePassword(service: service, account: acc, password: pastedPass)
                    }
                    do {
                        store.snapshot = try await store.client.importOvpn(
                            profileId: profileId,
                            name: store.config.activeProfile()?.name ?? "公司内网 (OpenVPN)",
                            content: content,
                            username: cleanUser.isEmpty ? nil : cleanUser
                        )
                        await store.loadConfig()
                        syncFields()
                        store.showToast("已导入 .ovpn 内容并更新凭据", isError: false)
                    } catch {
                        store.showToast("导入失败：\(error.localizedDescription)", isError: true)
                    }
                }
            }
            .preferredColorScheme(.dark)
        }
        .fileImporter(
            isPresented: $showingImporter,
            allowedContentTypes: [UTType(filenameExtension: "ovpn") ?? .plainText, .plainText],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                Task {
                    await store.importOvpn(
                        from: url,
                        profileName: url.deletingPathExtension().lastPathComponent,
                        username: username.isEmpty ? nil : username
                    )
                    syncFields()
                }
            }
        }
    }

    private func syncFields() {
        if let profile = store.config.activeProfile() {
            username = profile.username
            if !profile.username.isEmpty {
                let acc = KeychainHelper.accountName(profileId: profile.id, username: profile.username)
                hasStoredPassword = KeychainHelper.readPassword(service: profile.keychainService, account: acc) != nil
            } else {
                hasStoredPassword = false
            }
            if let ov = profile.remoteOverride {
                overrideEnabled = true
                overrideHost = ov.host
                overridePort = String(ov.port)
                overrideProto = ov.proto
            } else {
                overrideEnabled = false
            }
        }
        connectTimeout = String(store.config.vpn.connectTimeoutSeconds)
        disconnectTimeout = String(store.config.vpn.disconnectTimeoutSeconds)
    }

    private func saveCredentialsAndProfile() {
        var updated = store.config
        if let ct = Int(connectTimeout), ct > 0 {
            updated.vpn.connectTimeoutSeconds = ct
        }
        if let dt = Int(disconnectTimeout), dt > 0 {
            updated.vpn.disconnectTimeoutSeconds = dt
        }
        var keychainFailed = false
        let enteredPassword = password
        updated.updateActiveProfile { prof in
            prof.username = username.trimmingCharacters(in: .whitespaces)
            if overrideEnabled, !overrideHost.trimmingCharacters(in: .whitespaces).isEmpty,
               let port = Int(overridePort), port > 0 && port <= 65535 {
                prof.remoteOverride = RemoteOverride(
                    host: overrideHost.trimmingCharacters(in: .whitespaces),
                    port: port,
                    proto: overrideProto
                )
            } else {
                prof.remoteOverride = nil
            }
            if !enteredPassword.isEmpty && !prof.username.isEmpty {
                let acc = KeychainHelper.accountName(profileId: prof.id, username: prof.username)
                if !KeychainHelper.savePassword(service: prof.keychainService, account: acc, password: enteredPassword) {
                    keychainFailed = true
                }
            }
        }
        if keychainFailed {
            store.showToast("Keychain 密码保存失败，请检查系统钥匙串权限", isError: true)
            return
        }
        password = ""
        Task {
            _ = await store.saveConfig(updated)
            syncFields()
        }
    }
}

private struct OvpnPasteSheet: View {
    let initialUsername: String
    let onImport: (String, String, String) -> Void
    @Environment(\.dismiss) private var dismiss

    @State private var ovpnText: String = ""
    @State private var username: String = ""
    @State private var password: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("粘贴 .ovpn 配置内容")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            Text("完整粘贴含 <ca>、<cert>、<key>、<tls-crypt> XML 标签块的 .ovpn 文本。")
                .font(JF.Typography.body)
                .foregroundStyle(JF.Palette.secondary)

            TextEditor(text: $ovpnText)
                .scrollContentBackground(.hidden)
                .font(JF.Typography.mono)
                .foregroundStyle(JF.Palette.ink)
                .padding(10)
                .frame(minHeight: 240)
                .background(
                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                        .fill(JF.Palette.well)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                        .stroke(JF.Palette.hairline, lineWidth: 1)
                )

            HStack(spacing: 12) {
                JewelTextField(placeholder: "VPN 用户名（可选）", text: $username)
                JewelSecureField(placeholder: "VPN 密码（可选，存入 Keychain）", text: $password)
            }

            HStack(spacing: 10) {
                Spacer()
                SelectorChip(title: "取消") { dismiss() }
                SelectorChip(
                    title: "导入并保存",
                    isSelected: true,
                    disabled: ovpnText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ) {
                    onImport(ovpnText, username, password)
                    dismiss()
                }
            }
        }
        .padding(24)
        .frame(width: 620, height: 460)
        .background(JF.Palette.stage)
        .onAppear {
            username = initialUsername
        }
    }
}

private let quickLinkIconChoices: [String] = [
    "arrow.up.right",
    "globe",
    "chevron.left.forwardslash.chevron.right",
    "cube.box",
    "server.rack",
    "terminal",
    "doc.text",
    "bubble.left",
    "chart.bar",
    "bolt",
    "wrench",
    "star",
]

private enum QuickLinkSheet: Identifiable {
    case add
    case edit(QuickLink)

    var id: String {
        switch self {
        case .add: return "add-quicklink"
        case .edit(let link): return "edit-quicklink-\(link.id)"
        }
    }
}

private struct QuickLinkEditorSheet: View {
    let existing: QuickLink?
    let endpoints: [EndpointVar]
    let onSave: (QuickLink) -> Void
    @Environment(\.dismiss) private var dismiss

    @State private var name: String
    @State private var visibility: QuickLinkVisibility
    @State private var localUrl: String
    @State private var vpnUrl: String
    @State private var family: String
    @State private var icon: String
    @State private var note: String

    init(
        existing: QuickLink?,
        endpoints: [EndpointVar],
        onSave: @escaping (QuickLink) -> Void
    ) {
        self.existing = existing
        self.endpoints = endpoints
        self.onSave = onSave
        _name = State(initialValue: existing?.name ?? "")
        _visibility = State(initialValue: existing?.visibility ?? .always)
        _localUrl = State(initialValue: existing?.localUrl ?? "https://")
        _vpnUrl = State(initialValue: existing?.vpnUrl ?? "")
        _family = State(initialValue: existing?.family ?? "violet")
        _icon = State(initialValue: existing?.icon ?? "arrow.up.right")
        _note = State(initialValue: existing?.note ?? "")
    }

    private var canSave: Bool {
        !name.trimmingCharacters(in: .whitespaces).isEmpty &&
        !localUrl.trimmingCharacters(in: .whitespaces).isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(existing == nil ? "新增快捷导航" : "编辑快捷导航")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            Text("可配置任意公司或常用网址；设置「显示时机」或双地址后，随 VPN 开关自动切换。")
                .font(JF.Typography.caption)
                .foregroundStyle(JF.Palette.secondary)

            VStack(alignment: .leading, spacing: 6) {
                Text("显示时机")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                HStack(spacing: 8) {
                    SelectorChip(title: "始终显示", isSelected: visibility == .always) {
                        visibility = .always
                    }
                    SelectorChip(title: "仅 VPN 开启", isSelected: visibility == .vpnOnly) {
                        visibility = .vpnOnly
                    }
                    SelectorChip(title: "仅未开 VPN", isSelected: visibility == .localOnly) {
                        visibility = .localOnly
                    }
                    Spacer()
                }
            }

            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 5) {
                    Text("名称")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.secondary)
                    JewelTextField(placeholder: "如 GitLab / Nacos / GitHub", text: $name)
                }
                VStack(alignment: .leading, spacing: 5) {
                    Text("备注（可选）")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.secondary)
                    JewelTextField(placeholder: "简要说明", text: $note)
                }
            }

            VStack(alignment: .leading, spacing: 5) {
                Text("默认 / 本地地址")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                JewelTextField(placeholder: "https://github.com/ 或 https://gitlab.example.internal/", text: $localUrl, monospaced: true)
            }

            VStack(alignment: .leading, spacing: 5) {
                Text("VPN 开启时地址（可选，留空同上方）")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                JewelTextField(
                    placeholder: endpoints.isEmpty ? "http://10.10.1.10:8080/..." : "支持变量如 http://${vpn-gw}:8848/nacos",
                    text: $vpnUrl,
                    monospaced: true
                )
            }

            VStack(alignment: .leading, spacing: 6) {
                Text("宝石配色")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                HStack(spacing: 10) {
                    ForEach(JF.JewelFamily.allCases, id: \.rawValue) { fam in
                        let selected = family == fam.rawValue
                        Button {
                            family = fam.rawValue
                        } label: {
                            ZStack {
                                JewelSwatch(family: fam, size: 32)
                                if selected {
                                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                                        .stroke(JF.Palette.ink, lineWidth: 2)
                                        .frame(width: 34, height: 34)
                                }
                            }
                        }
                        .buttonStyle(.plain)
                    }
                    Spacer()
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                Text("图标")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 6), spacing: 8) {
                    ForEach(quickLinkIconChoices, id: \.self) { symbol in
                        let selected = icon == symbol
                        Button {
                            icon = symbol
                        } label: {
                            Image(systemName: symbol)
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(selected ? JF.Palette.stage : JF.Palette.ink)
                                .frame(maxWidth: .infinity)
                                .frame(height: 36)
                                .background(
                                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        .fill(selected ? JF.Palette.ink : JF.Palette.well)
                                )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            HStack(spacing: 10) {
                Spacer()
                SelectorChip(title: "取消") { dismiss() }
                SelectorChip(title: "保存导航", isSelected: true, disabled: !canSave) {
                    let cleanName = name.trimmingCharacters(in: .whitespaces)
                    let generatedId: String
                    if let ex = existing {
                        generatedId = ex.id
                    } else {
                        let slug = cleanName.lowercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
                        let suffix = String(Int(Date().timeIntervalSince1970) % 100000)
                        generatedId = slug.isEmpty ? "link-\(suffix)" : "\(slug)-\(suffix)"
                    }
                    let saved = QuickLink(
                        id: generatedId,
                        name: cleanName,
                        visibility: visibility,
                        localUrl: localUrl.trimmingCharacters(in: .whitespaces),
                        vpnUrl: vpnUrl.trimmingCharacters(in: .whitespaces).isEmpty ? nil : vpnUrl.trimmingCharacters(in: .whitespaces),
                        family: family,
                        icon: icon,
                        note: note.trimmingCharacters(in: .whitespaces)
                    )
                    onSave(saved)
                    dismiss()
                }
            }
            .padding(.top, 4)
        }
        .padding(24)
        .frame(width: 520)
        .background(JF.Palette.stage)
    }
}
