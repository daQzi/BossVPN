import AppKit
import BossVPNCore
import SwiftUI
import UniformTypeIdentifiers

enum ServicesSubTab: String, CaseIterable, Identifiable {
    case endpoints = "公共节点"
    case httpServices = "HTTP/HTTPS 服务"
    case hostAliases = "内网主机域名"
    var id: String { rawValue }
}

private enum ServicesSheet: Identifiable {
    case addEndpoint
    case editEndpoint(EndpointVar)
    case addService
    case editService(ServiceRule)
    case addAlias
    case editAlias(HostAlias)
    case importRules
    case exportRules

    var id: String {
        switch self {
        case .addEndpoint: return "add-endpoint"
        case .editEndpoint(let ep): return "edit-endpoint-\(ep.id)"
        case .addService: return "add-service"
        case .editService(let svc): return "edit-service-\(svc.id)"
        case .addAlias: return "add-alias"
        case .editAlias(let alias): return "edit-alias-\(alias.id)"
        case .importRules: return "import-rules"
        case .exportRules: return "export-rules"
        }
    }
}

struct ServicesView: View {
    @Bindable var store: AppStore
    @Binding var selectedSubTab: ServicesSubTab

    @State private var activeSheet: ServicesSheet?

    private var currentAddAction: () -> Void {
        switch selectedSubTab {
        case .endpoints:
            return { activeSheet = .addEndpoint }
        case .httpServices:
            return { activeSheet = .addService }
        case .hostAliases:
            return { activeSheet = .addAlias }
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: JF.Space.sectionGap) {
                // Page title + trailing add chip
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("节点与域名")
                            .font(JF.Typography.pageTitle)
                            .foregroundStyle(JF.Palette.ink)
                        Text("\(store.config.endpoints.count) 个节点 · \(store.config.services.count) 个服务 · \(store.config.hostAliases.count) 个主机别名")
                            .font(JF.Typography.body)
                            .foregroundStyle(JF.Palette.secondary)
                            .monospacedDigit()
                    }
                    Spacer()
                    HStack(spacing: JF.Space.chipGap) {
                        SelectorChip(
                            title: "导入规则",
                            systemImage: "square.and.arrow.down",
                            disabled: !store.isConnectedToDaemon
                        ) {
                            activeSheet = .importRules
                        }
                        SelectorChip(
                            title: "导出规则",
                            systemImage: "square.and.arrow.up"
                        ) {
                            activeSheet = .exportRules
                        }
                        SelectorChip(
                            title: "新增",
                            systemImage: "plus",
                            isSelected: true,
                            action: currentAddAction
                        )
                    }
                }

                // Selector chips row
                HStack(spacing: JF.Space.chipGap) {
                    ForEach(ServicesSubTab.allCases) { tab in
                        SelectorChip(
                            title: tab.rawValue,
                            isSelected: selectedSubTab == tab
                        ) {
                            withAnimation(.easeInOut(duration: 0.14)) {
                                selectedSubTab = tab
                            }
                        }
                    }
                    Spacer()
                }

                switch selectedSubTab {
                case .endpoints:
                    endpointsSection
                case .httpServices:
                    httpServicesSection
                case .hostAliases:
                    hostAliasesSection
                }
            }
            .padding(.horizontal, JF.Space.margin)
            .padding(.top, 26)
            .padding(.bottom, 104)
        }
        .background(JF.Palette.stage)
        .sheet(item: $activeSheet) { sheet in
            switch sheet {
            case .addEndpoint:
                EndpointEditorSheet(endpoint: nil) { saved in
                    saveEndpoint(saved)
                }
                .preferredColorScheme(.dark)
            case .editEndpoint(let ep):
                EndpointEditorSheet(endpoint: ep) { saved in
                    saveEndpoint(saved)
                }
                .preferredColorScheme(.dark)
            case .addService:
                ServiceEditorSheet(service: nil, endpoints: store.config.endpoints) { saved in
                    saveService(saved)
                }
                .preferredColorScheme(.dark)
            case .editService(let svc):
                ServiceEditorSheet(service: svc, endpoints: store.config.endpoints) { saved in
                    saveService(saved)
                }
                .preferredColorScheme(.dark)
            case .addAlias:
                HostAliasEditorSheet(
                    alias: nil,
                    suggestedVip: store.config.nextAvailableVip(),
                    endpoints: store.config.endpoints
                ) { saved in
                    saveAlias(saved)
                }
                .preferredColorScheme(.dark)
            case .editAlias(let alias):
                HostAliasEditorSheet(
                    alias: alias,
                    suggestedVip: store.config.nextAvailableVip(),
                    endpoints: store.config.endpoints
                ) { saved in
                    saveAlias(saved)
                }
                .preferredColorScheme(.dark)
            case .importRules:
                RulesImportSheet(store: store)
                    .preferredColorScheme(.dark)
            case .exportRules:
                RulesExportSheet(store: store)
                    .preferredColorScheme(.dark)
            }
        }
    }

    private func saveEndpoint(_ saved: EndpointVar) {
        var updated = store.config
        if let idx = updated.endpoints.firstIndex(where: { $0.id == saved.id }) {
            updated.endpoints[idx] = saved
        } else {
            updated.endpoints.append(saved)
        }
        Task { _ = await store.saveConfig(updated) }
    }

    private func saveService(_ saved: ServiceRule) {
        var updated = store.config
        if let idx = updated.services.firstIndex(where: { $0.id == saved.id }) {
            updated.services[idx] = saved
        } else {
            updated.services.append(saved)
        }
        Task { _ = await store.saveConfig(updated) }
    }

    private func saveAlias(_ saved: HostAlias) {
        var updated = store.config
        if let idx = updated.hostAliases.firstIndex(where: { $0.id == saved.id }) {
            updated.hostAliases[idx] = saved
        } else {
            updated.hostAliases.append(saved)
        }
        Task { _ = await store.saveConfig(updated) }
    }

    private var endpointsSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            JewelSectionHeader(
                family: .teal,
                title: "公共节点变量",
                countText: "改一处全局热生效"
            )

            if store.config.endpoints.isEmpty {
                JewelEmptyState(title: "暂无节点", subtitle: "点击右上角「新增」创建如 ${vpn-gw} 的公共节点变量。")
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(store.config.endpoints.enumerated()), id: \.element.id) { idx, ep in
                        JewelListRow(
                            family: .teal,
                            systemImage: "point.3.connected.trianglepath.dotted",
                            title: ep.name,
                            subtitle: "${\(ep.id)}" + (ep.note.isEmpty ? "" : " · \(ep.note)"),
                            showDivider: idx < store.config.endpoints.count - 1
                        ) {
                            HStack(spacing: 12) {
                                Text(ep.host)
                                    .font(JF.Typography.mono)
                                    .foregroundStyle(JF.Palette.secondary)
                                    .textSelection(.enabled)
                                Button("编辑") {
                                    activeSheet = .editEndpoint(ep)
                                }
                                .buttonStyle(.plain)
                                .font(JF.Typography.caption.weight(.semibold))
                                .foregroundStyle(JF.Palette.ink)
                                Button {
                                    var updated = store.config
                                    updated.endpoints.removeAll { $0.id == ep.id }
                                    Task { _ = await store.saveConfig(updated) }
                                } label: {
                                    Image(systemName: "trash")
                                        .foregroundStyle(JF.Palette.tertiary)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
            }
        }
    }

    private var httpServicesSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            JewelSectionHeader(
                family: .violet,
                title: "HTTP/HTTPS 服务",
                countText: "直绑 127.0.0.1:80/443"
            )

            if store.config.services.isEmpty {
                JewelEmptyState(title: "暂无服务", subtitle: "新增服务后，域名自动解析到本机并热切换本地 / VPN。")
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(store.config.services.enumerated()), id: \.element.id) { idx, svc in
                        JewelListRow(
                            family: .violet,
                            systemImage: svc.tlsDomains.isEmpty ? "globe" : "lock.fill",
                            title: svc.name + (svc.tlsDomains.isEmpty ? "" : " · HTTPS"),
                            subtitle: "\(svc.domains.joined(separator: ", "))  →  \(svc.vpn.upstream)\(svc.vpn.pathPrefix)",
                            showDivider: idx < store.config.services.count - 1
                        ) {
                            HStack(spacing: 14) {
                                Toggle("", isOn: Binding(
                                    get: { svc.enabled },
                                    set: { val in
                                        var updated = store.config
                                        if let i = updated.services.firstIndex(where: { $0.id == svc.id }) {
                                            updated.services[i].enabled = val
                                        }
                                        Task { _ = await store.saveConfig(updated) }
                                    }
                                ))
                                .toggleStyle(.switch)
                                .labelsHidden()
                                Button("编辑") {
                                    activeSheet = .editService(svc)
                                }
                                .buttonStyle(.plain)
                                .font(JF.Typography.caption.weight(.semibold))
                                .foregroundStyle(JF.Palette.ink)
                                Button {
                                    var updated = store.config
                                    updated.services.removeAll { $0.id == svc.id }
                                    Task { _ = await store.saveConfig(updated) }
                                } label: {
                                    Image(systemName: "trash")
                                        .foregroundStyle(JF.Palette.tertiary)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
            }
        }
    }

    private var hostAliasesSection: some View {
        VStack(alignment: .leading, spacing: 18) {
            JewelSectionHeader(
                family: .plum,
                title: "内网主机域名",
                countText: "Hosts 直连 / TCP 转发"
            )

            if store.config.hostAliases.isEmpty {
                JewelEmptyState(title: "暂无主机别名", subtitle: "例如 mysql-dev.company.local，IP 更换时只需改一处。")
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(store.config.hostAliases.enumerated()), id: \.element.id) { idx, alias in
                        let desc: String = alias.mode == .directHosts
                            ? "Hosts · 本地 \(alias.localHost ?? "-") · VPN \(alias.vpnHost ?? "-")"
                            : "TCP \(alias.vip ?? "-"):\(alias.listenPort ?? 0) · 本地 \(alias.localTarget ?? "-") · VPN \(alias.vpnTarget ?? "-")"
                        JewelListRow(
                            family: .plum,
                            systemImage: alias.mode == .directHosts ? "server.rack" : "arrow.left.arrow.right",
                            title: alias.domain,
                            subtitle: desc,
                            showDivider: idx < store.config.hostAliases.count - 1
                        ) {
                            HStack(spacing: 14) {
                                Toggle("", isOn: Binding(
                                    get: { alias.enabled },
                                    set: { val in
                                        var updated = store.config
                                        if let i = updated.hostAliases.firstIndex(where: { $0.id == alias.id }) {
                                            updated.hostAliases[i].enabled = val
                                        }
                                        Task { _ = await store.saveConfig(updated) }
                                    }
                                ))
                                .toggleStyle(.switch)
                                .labelsHidden()
                                Button("编辑") {
                                    activeSheet = .editAlias(alias)
                                }
                                .buttonStyle(.plain)
                                .font(JF.Typography.caption.weight(.semibold))
                                .foregroundStyle(JF.Palette.ink)
                                Button {
                                    var updated = store.config
                                    updated.hostAliases.removeAll { $0.id == alias.id }
                                    Task { _ = await store.saveConfig(updated) }
                                } label: {
                                    Image(systemName: "trash")
                                        .foregroundStyle(JF.Palette.tertiary)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
            }

            JewelPlate {
                VStack(alignment: .leading, spacing: 10) {
                    JewelSectionHeader(
                        family: nil,
                        title: "/etc/hosts 实时预览",
                        countText: store.snapshot.activeRoute == .vpn ? "VPN 模式" : "本地模式"
                    )
                    Text(store.config.hostsPreview(mode: store.snapshot.activeRoute))
                        .font(JF.Typography.mono)
                        .foregroundStyle(JF.Palette.secondary)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
    }
}

private struct EndpointEditorSheet: View {
    let endpoint: EndpointVar?
    let onSave: (EndpointVar) -> Void
    @Environment(\.dismiss) private var dismiss

    @State private var id: String
    @State private var name: String
    @State private var host: String
    @State private var note: String

    init(endpoint: EndpointVar?, onSave: @escaping (EndpointVar) -> Void) {
        self.endpoint = endpoint
        self.onSave = onSave
        _id = State(initialValue: endpoint?.id ?? "")
        _name = State(initialValue: endpoint?.name ?? "")
        _host = State(initialValue: endpoint?.host ?? "")
        _note = State(initialValue: endpoint?.note ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(endpoint == nil ? "新增公共节点" : "编辑公共节点")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)

            VStack(alignment: .leading, spacing: 12) {
                labeledField("变量 ID（如 vpn-gw）", text: $id, mono: true)
                    .disabled(endpoint != nil)
                    .opacity(endpoint != nil ? 0.6 : 1.0)
                labeledField("显示名称", text: $name)
                labeledField("IP 或内网域名", text: $host, mono: true)
                labeledField("备注（可选）", text: $note)
            }

            HStack(spacing: 10) {
                Spacer()
                SelectorChip(title: "取消") { dismiss() }
                SelectorChip(
                    title: "保存",
                    isSelected: true,
                    disabled: id.trimmingCharacters(in: .whitespaces).isEmpty || host.trimmingCharacters(in: .whitespaces).isEmpty
                ) {
                    onSave(EndpointVar(
                        id: id.trimmingCharacters(in: .whitespaces),
                        name: name.trimmingCharacters(in: .whitespaces),
                        host: host.trimmingCharacters(in: .whitespaces),
                        note: note.trimmingCharacters(in: .whitespaces)
                    ))
                    dismiss()
                }
            }
        }
        .padding(24)
        .frame(width: 440)
        .background(JF.Palette.stage)
    }
}

private struct ServiceEditorSheet: View {
    let service: ServiceRule?
    let endpoints: [EndpointVar]
    let onSave: (ServiceRule) -> Void
    @Environment(\.dismiss) private var dismiss

    @State private var id: String
    @State private var name: String
    @State private var domainsText: String
    @State private var tlsDomainsText: String
    @State private var localUpstream: String
    @State private var localPrefix: String
    @State private var localHost: String
    @State private var vpnUpstream: String
    @State private var vpnPrefix: String
    @State private var vpnHost: String
    @State private var stripHsts: Bool

    init(service: ServiceRule?, endpoints: [EndpointVar], onSave: @escaping (ServiceRule) -> Void) {
        self.service = service
        self.endpoints = endpoints
        self.onSave = onSave
        _id = State(initialValue: service?.id ?? "")
        _name = State(initialValue: service?.name ?? "")
        _domainsText = State(initialValue: service?.domains.joined(separator: ", ") ?? "")
        _tlsDomainsText = State(initialValue: service?.tlsDomains.joined(separator: ", ") ?? "")
        _localUpstream = State(initialValue: service?.local.upstream ?? "http://")
        _localPrefix = State(initialValue: service?.local.pathPrefix ?? "")
        _localHost = State(initialValue: service?.local.overrideHost ?? "")
        _vpnUpstream = State(initialValue: service?.vpn.upstream ?? "http://")
        _vpnPrefix = State(initialValue: service?.vpn.pathPrefix ?? "")
        _vpnHost = State(initialValue: service?.vpn.overrideHost ?? "")
        _stripHsts = State(
            initialValue: service.map { s in
                s.local.stripResponseHeaders.contains { $0.lowercased() == "strict-transport-security" }
            } ?? true
        )
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(service == nil ? "新增 HTTP/HTTPS 服务" : "编辑 HTTP/HTTPS 服务")
                    .font(JF.Typography.sectionHead)
                    .foregroundStyle(JF.Palette.ink)
                if !endpoints.isEmpty {
                    Text("可用变量：" + endpoints.map { "${\($0.id)}" }.joined(separator: "  "))
                        .font(JF.Typography.mono)
                        .foregroundStyle(JF.Palette.tertiary)
                }

                HStack(spacing: 12) {
                    labeledField("服务 ID", text: $id, mono: true)
                        .disabled(service != nil)
                        .opacity(service != nil ? 0.6 : 1.0)
                    labeledField("显示名称", text: $name)
                }
                labeledField("访问域名（逗号分隔）", text: $domainsText, mono: true)
                labeledField("启用本地 HTTPS 域名（逗号分隔）", text: $tlsDomainsText, mono: true)

                Rectangle().fill(JF.Palette.hairline).frame(height: 1)

                Text("本地线路").font(JF.Typography.rowTitle).foregroundStyle(JF.Palette.ink)
                labeledField("上游地址", text: $localUpstream, mono: true)
                HStack(spacing: 12) {
                    labeledField("路径前缀（可选）", text: $localPrefix, mono: true)
                    labeledField("覆盖 Host 头（可选）", text: $localHost, mono: true)
                }

                Rectangle().fill(JF.Palette.hairline).frame(height: 1)

                Text("VPN 线路").font(JF.Typography.rowTitle).foregroundStyle(JF.Palette.ink)
                labeledField("上游地址", text: $vpnUpstream, mono: true)
                HStack(spacing: 12) {
                    labeledField("路径前缀（如 /gitlab）", text: $vpnPrefix, mono: true)
                    labeledField("覆盖 Host 头（可选）", text: $vpnHost, mono: true)
                }

                Toggle(isOn: $stripHsts) {
                    Text("剥离 Strict-Transport-Security 响应头")
                        .font(JF.Typography.body)
                        .foregroundStyle(JF.Palette.ink)
                }
                .toggleStyle(.switch)

                HStack(spacing: 10) {
                    Spacer()
                    SelectorChip(title: "取消") { dismiss() }
                    SelectorChip(
                        title: "保存",
                        isSelected: true,
                        disabled: id.isEmpty || name.isEmpty || splitList(domainsText).isEmpty
                    ) {
                        let domains = splitList(domainsText)
                        let tls = splitList(tlsDomainsText)
                        let strip = stripHsts ? ["Strict-Transport-Security"] : []
                        let openUrl: String?
                        if let existingOpen = service?.openUrl, !existingOpen.trimmingCharacters(in: .whitespaces).isEmpty {
                            openUrl = existingOpen
                        } else {
                            openUrl = domains.first.map { d in
                                (tls.contains(d) ? "https://" : "http://") + "\(d)/"
                            }
                        }
                        let svc = ServiceRule(
                            id: id.trimmingCharacters(in: .whitespaces),
                            name: name.trimmingCharacters(in: .whitespaces),
                            enabled: service?.enabled ?? true,
                            domains: domains,
                            tlsDomains: tls,
                            openUrl: openUrl,
                            local: HttpRouteTarget(
                                upstream: localUpstream.trimmingCharacters(in: .whitespaces),
                                pathPrefix: localPrefix.trimmingCharacters(in: .whitespaces),
                                overrideHost: localHost.trimmingCharacters(in: .whitespaces).isEmpty ? nil : localHost.trimmingCharacters(in: .whitespaces),
                                stripResponseHeaders: strip
                            ),
                            vpn: HttpRouteTarget(
                                upstream: vpnUpstream.trimmingCharacters(in: .whitespaces),
                                pathPrefix: vpnPrefix.trimmingCharacters(in: .whitespaces),
                                overrideHost: vpnHost.trimmingCharacters(in: .whitespaces).isEmpty ? nil : vpnHost.trimmingCharacters(in: .whitespaces),
                                stripResponseHeaders: strip
                            )
                        )
                        onSave(svc)
                        dismiss()
                    }
                }
                .padding(.top, 6)
            }
            .padding(24)
        }
        .frame(width: 560, height: 600)
        .background(JF.Palette.stage)
    }

    private func splitList(_ raw: String) -> [String] {
        raw.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }
}

private struct HostAliasEditorSheet: View {
    let alias: HostAlias?
    let suggestedVip: String
    let endpoints: [EndpointVar]
    let onSave: (HostAlias) -> Void
    @Environment(\.dismiss) private var dismiss

    @State private var name: String
    @State private var domain: String
    @State private var mode: HostAliasMode
    @State private var localHost: String
    @State private var vpnHost: String
    @State private var vip: String
    @State private var listenPort: String
    @State private var localTarget: String
    @State private var vpnTarget: String
    @State private var note: String

    init(
        alias: HostAlias?,
        suggestedVip: String,
        endpoints: [EndpointVar],
        onSave: @escaping (HostAlias) -> Void
    ) {
        self.alias = alias
        self.suggestedVip = suggestedVip
        self.endpoints = endpoints
        self.onSave = onSave
        _name = State(initialValue: alias?.name ?? "")
        _domain = State(initialValue: alias?.domain ?? "")
        _mode = State(initialValue: alias?.mode ?? .directHosts)
        _localHost = State(initialValue: alias?.localHost ?? "")
        _vpnHost = State(initialValue: alias?.vpnHost ?? "")
        _vip = State(initialValue: alias?.vip ?? suggestedVip)
        _listenPort = State(initialValue: alias?.listenPort.map(String.init) ?? "3306")
        _localTarget = State(initialValue: alias?.localTarget ?? "")
        _vpnTarget = State(initialValue: alias?.vpnTarget ?? "")
        _note = State(initialValue: alias?.note ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(alias == nil ? "新增内网主机域名" : "编辑内网主机域名")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            if !endpoints.isEmpty {
                Text("可用变量：" + endpoints.map { "${\($0.id)}" }.joined(separator: "  "))
                    .font(JF.Typography.mono)
                    .foregroundStyle(JF.Palette.tertiary)
            }

            HStack(spacing: 8) {
                SelectorChip(title: "Hosts 直连", isSelected: mode == .directHosts) {
                    mode = .directHosts
                }
                SelectorChip(title: "TCP 端口转发", isSelected: mode == .tcpProxy) {
                    mode = .tcpProxy
                }
                Spacer()
            }

            HStack(spacing: 12) {
                labeledField("显示名称", text: $name)
                labeledField("自定义域名", text: $domain, mono: true)
            }

            if mode == .directHosts {
                HStack(spacing: 12) {
                    labeledField("本地 IP / 主机", text: $localHost, mono: true)
                    labeledField("VPN IP / 主机（留空同本地）", text: $vpnHost, mono: true)
                }
            } else {
                HStack(spacing: 12) {
                    labeledField("回环 VIP", text: $vip, mono: true)
                    labeledField("监听端口", text: $listenPort, mono: true)
                        .frame(width: 110)
                }
                HStack(spacing: 12) {
                    labeledField("本地目标 (host:port)", text: $localTarget, mono: true)
                    labeledField("VPN 目标 (host:port)", text: $vpnTarget, mono: true)
                }
            }

            labeledField("备注（可选）", text: $note)

            HStack(spacing: 10) {
                Spacer()
                SelectorChip(title: "取消") { dismiss() }
                SelectorChip(
                    title: "保存",
                    isSelected: true,
                    disabled: domain.trimmingCharacters(in: .whitespaces).isEmpty
                ) {
                    let cleanDom = domain.trimmingCharacters(in: .whitespaces).lowercased()
                    let id = alias?.id ?? cleanDom.replacingOccurrences(of: ".", with: "-")
                    let saved = HostAlias(
                        id: id,
                        name: name.trimmingCharacters(in: .whitespaces).isEmpty ? cleanDom : name.trimmingCharacters(in: .whitespaces),
                        domain: cleanDom,
                        enabled: alias?.enabled ?? true,
                        mode: mode,
                        localHost: mode == .directHosts ? localHost.trimmingCharacters(in: .whitespaces) : nil,
                        vpnHost: mode == .directHosts ? (vpnHost.trimmingCharacters(in: .whitespaces).isEmpty ? localHost.trimmingCharacters(in: .whitespaces) : vpnHost.trimmingCharacters(in: .whitespaces)) : nil,
                        vip: mode == .tcpProxy ? vip.trimmingCharacters(in: .whitespaces) : nil,
                        listenPort: mode == .tcpProxy ? Int(listenPort) : nil,
                        localTarget: mode == .tcpProxy ? localTarget.trimmingCharacters(in: .whitespaces) : nil,
                        vpnTarget: mode == .tcpProxy ? (vpnTarget.trimmingCharacters(in: .whitespaces).isEmpty ? localTarget.trimmingCharacters(in: .whitespaces) : vpnTarget.trimmingCharacters(in: .whitespaces)) : nil,
                        note: note.trimmingCharacters(in: .whitespaces)
                    )
                    onSave(saved)
                    dismiss()
                }
            }
            .padding(.top, 4)
        }
        .padding(24)
        .frame(width: 540)
        .background(JF.Palette.stage)
    }
}

private func labeledField(_ label: String, text: Binding<String>, mono: Bool = false) -> some View {
    VStack(alignment: .leading, spacing: 5) {
        Text(label)
            .font(JF.Typography.caption)
            .foregroundStyle(JF.Palette.secondary)
        JewelTextField(placeholder: label, text: text, monospaced: mono)
    }
}

struct RulesExportSheet: View {
    @Bindable var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var jsonText: String
    @State private var errorText: String?

    init(store: AppStore) {
        self.store = store
        do {
            _jsonText = State(initialValue: try store.config.exportRulesJSON())
            _errorText = State(initialValue: nil)
        } catch {
            _jsonText = State(initialValue: "")
            _errorText = State(initialValue: error.localizedDescription)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("导出团队规则")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            Text("仅导出公共节点、HTTP/HTTPS 服务、内网主机域名、快捷导航与自定义分流网段，不含任何个人账号密码或 .ovpn 证书。")
                .font(JF.Typography.caption)
                .foregroundStyle(JF.Palette.secondary)

            if let errorText {
                Text("导出失败：\(errorText)")
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.amberGold)
            } else {
                ScrollView {
                    Text(jsonText)
                        .font(JF.Typography.mono)
                        .foregroundStyle(JF.Palette.ink.opacity(0.92))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(12)
                .frame(height: 300)
                .background(
                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                        .fill(JF.Palette.well)
                )
            }

            HStack(spacing: 10) {
                SelectorChip(title: "一键复制 JSON", systemImage: "doc.on.doc", disabled: jsonText.isEmpty) {
                    store.copyToClipboard(jsonText, label: "BossVPN 规则 JSON")
                }
                SelectorChip(title: "保存为 .json 文件…", systemImage: "square.and.arrow.down", isSelected: true, disabled: jsonText.isEmpty) {
                    let panel = NSSavePanel()
                    panel.allowedContentTypes = [.json]
                    panel.nameFieldStringValue = "bossvpn-rules.json"
                    if panel.runModal() == .OK, let url = panel.url {
                        do {
                            try jsonText.write(to: url, atomically: true, encoding: .utf8)
                            store.showToast("已导出规则至 \(url.lastPathComponent)", isError: false)
                            dismiss()
                        } catch {
                            store.showToast("保存失败：\(error.localizedDescription)", isError: true)
                        }
                    }
                }
                Spacer()
                SelectorChip(title: "关闭") { dismiss() }
            }
        }
        .padding(24)
        .frame(width: 580)
        .background(JF.Palette.stage)
    }
}

struct RulesImportSheet: View {
    @Bindable var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var rawJson: String = ""
    @State private var replaceExisting: Bool = true
    @State private var isSaving: Bool = false

    private var parsedResult: Result<RulesBundle, Error>? {
        let trimmed = rawJson.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        return Result { try AppConfig.decodeRulesBundle(from: Data(trimmed.utf8)) }
    }

    private var parsedBundle: RulesBundle? {
        if case .success(let b) = parsedResult { return b }
        return nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("导入团队规则")
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            Text("仅导入公共节点、服务、域名、快捷导航与自定义网段，不会覆盖你本机的 .ovpn、用户名或 Keychain 密码。")
                .font(JF.Typography.caption)
                .foregroundStyle(JF.Palette.secondary)

            HStack(spacing: JF.Space.chipGap) {
                SelectorChip(title: "覆盖团队规则（推荐）", isSelected: replaceExisting) {
                    replaceExisting = true
                }
                SelectorChip(title: "增量合并（保留已有）", isSelected: !replaceExisting) {
                    replaceExisting = false
                }
                Spacer()
                SelectorChip(title: "选择 JSON 文件…", systemImage: "folder") {
                    let panel = NSOpenPanel()
                    panel.allowedContentTypes = [.json, .plainText]
                    panel.allowsMultipleSelection = false
                    if panel.runModal() == .OK, let url = panel.url {
                        if let text = try? String(contentsOf: url, encoding: .utf8) {
                            rawJson = text
                        } else {
                            store.showToast("无法读取选中的文件", isError: true)
                        }
                    }
                }
                SelectorChip(title: "从剪贴板粘贴", systemImage: "doc.on.clipboard") {
                    if let text = NSPasteboard.general.string(forType: .string) {
                        rawJson = text
                    }
                }
            }

            TextEditor(text: $rawJson)
                .font(JF.Typography.mono)
                .scrollContentBackground(.hidden)
                .padding(10)
                .frame(height: 240)
                .foregroundStyle(JF.Palette.ink)
                .background(
                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                        .fill(JF.Palette.well)
                )

            Group {
                switch parsedResult {
                case .success(let b):
                    Text("解析成功：\(b.endpoints.count) 节点 · \(b.services.count) 服务 · \(b.hostAliases.count) 主机别名 · \(b.quickLinks.count) 快捷导航 · \(b.customRoutes.count) 网段")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.secondary)
                case .failure(let err):
                    Text("JSON 解析失败：\(err.localizedDescription)")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.amberGold)
                case nil:
                    Text("请选择团队规则 .json 文件，或粘贴 BossVPN 导出的规则 JSON。")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.tertiary)
                }
            }

            HStack(spacing: 10) {
                Spacer()
                SelectorChip(title: "取消") { dismiss() }
                SelectorChip(
                    title: isSaving ? "导入中…" : "确认导入并热生效",
                    isSelected: true,
                    disabled: parsedBundle == nil || isSaving || !store.isConnectedToDaemon
                ) {
                    guard let bundle = parsedBundle else { return }
                    isSaving = true
                    let updated = store.config.applyingRulesBundle(bundle, replaceExisting: replaceExisting)
                    Task {
                        let ok = await store.saveConfig(updated)
                        isSaving = false
                        if ok {
                            store.showToast("团队规则已导入并热生效", isError: false)
                            dismiss()
                        }
                    }
                }
            }
        }
        .padding(24)
        .frame(width: 600)
        .background(JF.Palette.stage)
    }
}
