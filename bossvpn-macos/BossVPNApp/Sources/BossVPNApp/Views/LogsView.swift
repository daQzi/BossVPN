import BossVPNCore
import SwiftUI

struct LogsView: View {
    @Bindable var store: AppStore
    @State private var channelFilter: String = "all"
    @State private var searchText: String = ""

    private var filteredLogs: [LogEntry] {
        store.logs.filter { entry in
            let matchChannel = channelFilter == "all" || entry.source.rawValue == channelFilter
            let matchText = searchText.isEmpty || entry.line.localizedCaseInsensitiveContains(searchText)
            return matchChannel && matchText
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("实时日志")
                        .font(JF.Typography.pageTitle)
                        .foregroundStyle(JF.Palette.ink)
                    Text("共 \(filteredLogs.count) 条记录")
                        .font(JF.Typography.body)
                        .foregroundStyle(JF.Palette.secondary)
                        .monospacedDigit()
                }
                Spacer()
                SelectorChip(title: "复制全部", systemImage: "doc.on.doc") {
                    let dump = filteredLogs.map { "[\($0.ts)] [\($0.source.rawValue)/\($0.level.rawValue)] \($0.line)" }.joined(separator: "\n")
                    store.copyToClipboard(dump, label: "日志")
                }
                SelectorChip(title: "刷新", systemImage: "arrow.clockwise", isSelected: true) {
                    Task { await store.loadLogs() }
                }
            }

            HStack(spacing: JF.Space.chipGap) {
                SelectorChip(title: "全部", isSelected: channelFilter == "all") { channelFilter = "all" }
                SelectorChip(title: "Daemon", isSelected: channelFilter == "daemon") { channelFilter = "daemon" }
                SelectorChip(title: "OpenVPN", isSelected: channelFilter == "openvpn") { channelFilter = "openvpn" }
                Spacer()
                JewelTextField(placeholder: "关键字过滤", text: $searchText)
                    .frame(width: 240)
            }

            JewelPlate(padding: 16) {
                if filteredLogs.isEmpty {
                    JewelEmptyState(title: "暂无日志", subtitle: "连接 VPN 或执行操作后，事件将实时显示在此。")
                } else {
                    ScrollViewReader { proxy in
                        ScrollView {
                            LazyVStack(alignment: .leading, spacing: 6) {
                                ForEach(filteredLogs) { entry in
                                    HStack(alignment: .top, spacing: 10) {
                                        Text(entry.ts)
                                            .foregroundStyle(JF.Palette.tertiary)
                                            .frame(width: 144, alignment: .leading)
                                        HStack(spacing: 4) {
                                            if entry.level == .error {
                                                Image(systemName: "exclamationmark.circle")
                                                    .foregroundStyle(JF.Palette.ink)
                                            }
                                            Text(entry.source.rawValue.uppercased())
                                                .foregroundStyle(entry.level == .error ? JF.Palette.ink : JF.Palette.secondary)
                                        }
                                        .frame(width: 78, alignment: .leading)
                                        Text(entry.line)
                                            .foregroundStyle(entry.level == .error ? JF.Palette.ink : JF.Palette.secondary)
                                            .textSelection(.enabled)
                                            .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                    .font(JF.Typography.mono)
                                    .id(entry.id)
                                }
                            }
                        }
                        .onChange(of: filteredLogs.count) { _, _ in
                            if let last = filteredLogs.last {
                                proxy.scrollTo(last.id, anchor: .bottom)
                            }
                        }
                    }
                }
            }
        }
        .padding(.horizontal, JF.Space.margin)
        .padding(.top, 26)
        .padding(.bottom, 104)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(JF.Palette.stage)
    }
}
