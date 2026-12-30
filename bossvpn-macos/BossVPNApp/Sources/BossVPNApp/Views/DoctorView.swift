import AppKit
import BossVPNCore
import SwiftUI

private let mavenSettingsSnippet = """
<mirrors>
  <mirror>
    <id>company-nexus</id>
    <mirrorOf>*</mirrorOf>
    <url>https://nexus.example.internal/repository/maven-public/</url>
  </mirror>
</mirrors>
"""

struct DoctorView: View {
    @Bindable var store: AppStore

    private var passCount: Int {
        store.doctorReport?.checks.filter { $0.status == .pass }.count ?? 0
    }

    private var issueCount: Int {
        store.doctorReport?.checks.filter { $0.status != .pass }.count ?? 0
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: JF.Space.sectionGap) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("系统诊断")
                            .font(JF.Typography.pageTitle)
                            .foregroundStyle(JF.Palette.ink)
                        Text("后台服务 v\(store.snapshot.daemonVersion) · " + (store.doctorReport.map { "上次检测 \($0.generatedAt)" } ?? "检测路由与域名"))
                            .font(JF.Typography.body)
                            .foregroundStyle(JF.Palette.secondary)
                    }
                    Spacer()
                    SelectorChip(
                        title: store.isInstallingDaemon ? "安装中…" : "安装 / 重装服务",
                        systemImage: "wrench.and.screwdriver",
                        disabled: !store.canChangeMode
                    ) {
                        Task { await store.installDaemonWithAdminPrompt() }
                    }
                    SelectorChip(title: "重新检测", systemImage: "arrow.clockwise", isSelected: true) {
                        Task { await store.runDoctor() }
                    }
                }

                if store.doctorReport != nil {
                    HeroStatPair(
                        leftValue: "\(passCount)",
                        leftLabel: "通过项",
                        rightValue: "\(issueCount)",
                        rightLabel: "待处理"
                    )
                }

                if !store.isConnectedToDaemon {
                    JewelPlate {
                        VStack(alignment: .leading, spacing: 12) {
                            JewelSectionHeader(family: .amber, title: "守护进程尚未安装")
                            Text("点击右上角「安装 / 重装服务」输入本机密码授权一次，即可完成全部后台服务与内置 OpenVPN 内核安装。")
                                .font(JF.Typography.body)
                                .foregroundStyle(JF.Palette.secondary)
                            Text("sudo /Applications/BossVPN.app/Contents/Resources/bin/bossvpn install-daemon --user \"$(whoami)\" --binary /Applications/BossVPN.app/Contents/Resources/bin/bossvpnd")
                                .font(JF.Typography.mono)
                                .foregroundStyle(JF.Palette.tertiary)
                                .textSelection(.enabled)
                                .padding(12)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(
                                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                                        .fill(JF.Palette.well)
                                )
                        }
                    }
                } else if let checks = store.doctorReport?.checks {
                    VStack(spacing: 0) {
                        ForEach(Array(checks.enumerated()), id: \.element.id) { idx, check in
                            let isPass = check.status == .pass
                            JewelListRow(
                                family: isPass ? .navy : .amber,
                                systemImage: isPass ? "checkmark" : "exclamationmark.circle",
                                title: check.title,
                                subtitle: check.fixHint.map { "\(check.detail) · 建议：\($0)" } ?? check.detail,
                                showDivider: idx < checks.count - 1
                            ) {
                                Text(isPass ? "正常" : (check.status == .warn ? "注意" : "异常"))
                                    .font(JF.Typography.caption.weight(.semibold))
                                    .foregroundStyle(isPass ? JF.Palette.secondary : JF.Palette.amberGold)
                            }
                        }
                    }
                }

                if store.snapshot.status == .vpnReady {
                    NavigationChecks(config: store.config, mode: store.vpnMode)
                        .id(store.snapshot.connectedSinceEpoch)
                }

                // Maven settings.xml & Git configuration plate
                JewelPlate {
                    VStack(alignment: .leading, spacing: 14) {
                        JewelSectionHeader(family: .violet, title: "Maven settings.xml 与 Git 指引")
                        Text("统一使用团队规则域名（导入规则 JSON 后自动生效），Git 仓库直接使用 https://gitlab.example.internal/...，无需配置代理或 PAC。Maven 镜像 XML 示例：")
                            .font(JF.Typography.body)
                            .foregroundStyle(JF.Palette.secondary)

                        Text(mavenSettingsSnippet)
                            .font(JF.Typography.mono)
                            .foregroundStyle(JF.Palette.ink.opacity(0.9))
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(14)
                            .background(
                                RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                                    .fill(JF.Palette.well)
                            )

                        HStack(spacing: 10) {
                            SelectorChip(title: "复制 Maven XML", systemImage: "doc.on.doc", isSelected: true) {
                                store.copyToClipboard(mavenSettingsSnippet, label: "Maven mirror XML")
                            }
                            SelectorChip(title: "打开 ~/.m2/settings.xml", systemImage: "folder") {
                                openMavenSettings()
                            }
                            Spacer()
                        }
                    }
                }

                // FlClash直连规则 plate
                if !store.flclashRules.isEmpty {
                    JewelPlate {
                        VStack(alignment: .leading, spacing: 14) {
                            HStack {
                                JewelSectionHeader(family: .teal, title: "FlClash / Mihomo 直连规则")
                                SelectorChip(title: "复制 YAML", systemImage: "doc.on.doc", isSelected: true) {
                                    store.copyToClipboard(store.flclashRules, label: "FlClash 直连规则")
                                }
                            }
                            Text("粘贴到 FlClash rules 顶部，避免 TUN 接管公司内网流量。")
                                .font(JF.Typography.body)
                                .foregroundStyle(JF.Palette.secondary)
                            Text(store.flclashRules)
                                .font(JF.Typography.mono)
                                .foregroundStyle(JF.Palette.secondary)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(14)
                                .background(
                                    RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                                        .fill(JF.Palette.well)
                                )
                        }
                    }
                }
            }
            .padding(.horizontal, JF.Space.margin)
            .padding(.top, 26)
            .padding(.bottom, 104)
        }
        .background(JF.Palette.stage)
        .task(id: store.snapshot.activeRoute) {
            if store.isConnectedToDaemon && store.doctorReport == nil { await store.runDoctor() }
        }
    }

    private func openMavenSettings() {
        let m2Dir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".m2")
        let settingsURL = m2Dir.appendingPathComponent("settings.xml")
        if FileManager.default.fileExists(atPath: settingsURL.path) {
            NSWorkspace.shared.open(settingsURL)
        } else {
            try? FileManager.default.createDirectory(at: m2Dir, withIntermediateDirectories: true)
            NSWorkspace.shared.open(m2Dir)
            store.showToast("尚未创建 settings.xml，已打开 ~/.m2 目录", isError: false)
        }
    }
}
