import SwiftUI

enum MainTab: String, CaseIterable, Identifiable {
    case overview
    case vpnRoutes
    case services
    case logs
    case doctor

    var id: String { rawValue }

    var label: String {
        switch self {
        case .overview: return "概览"
        case .vpnRoutes: return "分流网段"
        case .services: return "节点域名"
        case .logs: return "日志"
        case .doctor: return "诊断"
        }
    }

    func icon(active: Bool) -> String {
        switch self {
        case .overview: return active ? "square.grid.2x2.fill" : "square.grid.2x2"
        case .vpnRoutes: return active ? "arrow.triangle.branch" : "arrow.triangle.branch"
        case .services: return active ? "globe.desk.fill" : "globe"
        case .logs: return active ? "text.alignleft" : "text.alignleft"
        case .doctor: return active ? "waveform.path.ecg.rectangle.fill" : "waveform.path.ecg"
        }
    }
}

struct MainWindowView: View {
    @Bindable var store: AppStore
    @State private var selectedTab: MainTab = .overview
    @State private var initialServicesSubTab: ServicesSubTab = .endpoints

    var body: some View {
        ZStack(alignment: .bottom) {
            JF.Palette.stage
                .ignoresSafeArea()

            Group {
                switch selectedTab {
                case .overview:
                    OverviewView(
                        store: store,
                        onOpenTab: { tab in
                            selectedTab = tab
                        },
                        onOpenServicesSubTab: { sub in
                            initialServicesSubTab = sub
                            selectedTab = .services
                        }
                    )
                case .vpnRoutes:
                    VpnRoutesView(store: store)
                case .services:
                    ServicesView(store: store, selectedSubTab: $initialServicesSubTab)
                case .logs:
                    LogsView(store: store)
                case .doctor:
                    DoctorView(store: store)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                VStack(spacing: 10) {
                    if let msg = store.toastMessage {
                        HStack(spacing: 8) {
                            if store.toastIsError {
                                Image(systemName: "exclamationmark.circle")
                                    .font(.system(size: 13, weight: .semibold))
                            }
                            Text(msg)
                                .font(JF.Typography.caption.weight(.semibold))
                                .lineLimit(2)
                        }
                        .foregroundStyle(JF.Palette.stage)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 9)
                        .background(JF.Palette.ink, in: Capsule())
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                    }

                    FloatingTabBar(
                        selection: $selectedTab,
                        label: { $0.label },
                        icon: { tab, active in tab.icon(active: active) },
                        badgeCount: { tab in
                            tab == .vpnRoutes ? store.snapshot.uncoveredTargets.count : 0
                        }
                    )
                }
                .background(
                    LinearGradient(
                        colors: [JF.Palette.stage.opacity(0.0), JF.Palette.stage.opacity(0.92), JF.Palette.stage],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .allowsHitTesting(false)
                )
            }
        }
        .animation(.easeInOut(duration: 0.18), value: store.toastMessage)
        .task {
            await store.refreshAll()
        }
    }
}
