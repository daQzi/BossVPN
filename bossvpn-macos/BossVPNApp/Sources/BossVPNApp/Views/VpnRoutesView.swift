import BossVPNCore
import SwiftUI

struct VpnRoutesView: View {
    @Bindable var store: AppStore

    @State private var newCidr: String = ""
    @State private var newNote: String = ""

    var body: some View {
        if store.vpnMode == .frp {
            VStack(alignment: .leading, spacing: 16) {
                Text("FRP 分流网段")
                    .font(JF.Typography.pageTitle)
                    .foregroundStyle(JF.Palette.ink)
                JewelEmptyState(title: "由 FRP 管理路由与 DNS", subtitle: "可访问范围由 FRP 服务提供。切回 OpenVPN 后可继续编辑原网段。")
                Spacer()
            }
            .padding(JF.Space.margin)
        } else {
            openVPNRoutes
        }
    }

    private var openVPNRoutes: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: JF.Space.sectionGap) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("分流网段")
                        .font(JF.Typography.pageTitle)
                        .foregroundStyle(JF.Palette.ink)
                    Text("自定义网段无需修改原始 .ovpn，已连接 VPN 时直接热下发至 utun。")
                        .font(JF.Typography.body)
                        .foregroundStyle(JF.Palette.secondary)
                }

                HeroStatPair(
                    leftValue: "\(store.snapshot.effectiveVpnRoutes.count)",
                    leftLabel: "生效网段",
                    rightValue: "\(store.snapshot.uncoveredTargets.count)",
                    rightLabel: "未覆盖 IP"
                )

                // Uncovered routes plate (Amber)
                if !store.snapshot.uncoveredTargets.isEmpty {
                    JewelPlate {
                        VStack(alignment: .leading, spacing: 12) {
                            JewelSectionHeader(
                                family: .amber,
                                title: "待补齐的内网地址",
                                countText: "\(store.snapshot.uncoveredTargets.count) 项"
                            )

                            ForEach(Array(store.snapshot.uncoveredTargets.enumerated()), id: \.element.id) { idx, target in
                                JewelListRow(
                                    family: .amber,
                                    systemImage: "exclamationmark.triangle",
                                    title: target.ip,
                                    subtitle: target.sourceLabel,
                                    showDivider: idx < store.snapshot.uncoveredTargets.count - 1
                                ) {
                                    HStack(spacing: 8) {
                                        SelectorChip(
                                            title: "加入 \(target.suggestedCidr24)",
                                            isSelected: true
                                        ) {
                                            Task {
                                                await store.quickAddVpnRoute(
                                                    cidr: target.suggestedCidr24,
                                                    note: "自动补齐: \(target.sourceLabel)"
                                                )
                                            }
                                        }
                                        SelectorChip(title: "加入 /32") {
                                            Task {
                                                await store.quickAddVpnRoute(
                                                    cidr: target.suggestedCidr32,
                                                    note: "自动补齐: \(target.sourceLabel)"
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Add custom CIDR plate
                JewelPlate {
                    VStack(alignment: .leading, spacing: 14) {
                        JewelSectionHeader(
                            family: .navy,
                            title: "自定义分流网段",
                            countText: "\((store.config.activeProfile()?.customRoutes.count) ?? 0) 条"
                        )

                        HStack(spacing: 10) {
                            JewelTextField(placeholder: "CIDR，例如 10.10.88.0/24", text: $newCidr, monospaced: true)
                            JewelTextField(placeholder: "备注（可选）", text: $newNote)
                                .frame(maxWidth: 220)
                            SelectorChip(title: "添加网段", systemImage: "plus", isSelected: true) {
                                let cidr = newCidr.trimmingCharacters(in: .whitespaces)
                                guard !cidr.isEmpty else { return }
                                let note = newNote.trimmingCharacters(in: .whitespaces)
                                newCidr = ""
                                newNote = ""
                                Task { await store.quickAddVpnRoute(cidr: cidr, note: note) }
                            }
                        }

                        let custom = store.config.activeProfile()?.customRoutes ?? []
                        if custom.isEmpty {
                            JewelEmptyState(title: "暂无自定义网段", subtitle: "上方输入 CIDR 即可热添加到当前隧道。")
                        } else {
                            VStack(spacing: 0) {
                                ForEach(Array(custom.enumerated()), id: \.element.cidr) { idx, entry in
                                    JewelListRow(
                                        family: .navy,
                                        systemImage: "network",
                                        title: entry.cidr,
                                        subtitle: entry.note.isEmpty ? "自定义分流" : entry.note,
                                        showDivider: idx < custom.count - 1
                                    ) {
                                        HStack(spacing: 14) {
                                            Toggle("", isOn: Binding(
                                                get: { entry.enabled },
                                                set: { val in
                                                    var updated = store.config
                                                    updated.updateActiveProfile { p in
                                                        if idx < p.customRoutes.count {
                                                            p.customRoutes[idx].enabled = val
                                                        }
                                                    }
                                                    Task { _ = await store.saveConfig(updated) }
                                                }
                                            ))
                                            .toggleStyle(.switch)
                                            .labelsHidden()
                                            Button {
                                                var updated = store.config
                                                updated.updateActiveProfile { p in
                                                    p.customRoutes.removeAll { $0.cidr == entry.cidr }
                                                }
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

                // .ovpn native routes plate
                JewelPlate {
                    VStack(alignment: .leading, spacing: 14) {
                        HStack {
                            JewelSectionHeader(
                                family: nil,
                                title: ".ovpn 原生网段",
                                countText: "\(store.snapshot.ovpnRoutes.count) 条"
                            )
                            Toggle("", isOn: Binding(
                                get: { store.config.activeProfile()?.keepOvpnRoutes ?? true },
                                set: { val in
                                    var updated = store.config
                                    updated.updateActiveProfile { $0.keepOvpnRoutes = val }
                                    Task { _ = await store.saveConfig(updated) }
                                }
                            ))
                            .toggleStyle(.switch)
                            .labelsHidden()
                        }

                        if store.snapshot.ovpnRoutes.isEmpty {
                            Text("未检测到 .ovpn 内置 route 指令。")
                                .font(JF.Typography.body)
                                .foregroundStyle(JF.Palette.tertiary)
                        } else {
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: 165), spacing: 8)], alignment: .leading, spacing: 8) {
                                ForEach(store.snapshot.ovpnRoutes, id: \.self) { route in
                                    Text(route)
                                        .font(JF.Typography.mono)
                                        .foregroundStyle(JF.Palette.secondary)
                                        .padding(.horizontal, 12)
                                        .padding(.vertical, 7)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .background(
                                            RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                                                .fill(JF.Palette.well)
                                        )
                                }
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, JF.Space.margin)
            .padding(.top, 26)
            .padding(.bottom, 104)
        }
        .background(JF.Palette.stage)
    }
}
