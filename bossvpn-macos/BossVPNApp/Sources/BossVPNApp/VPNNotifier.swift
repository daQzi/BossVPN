import BossVPNCore
import Foundation
import UserNotifications

@MainActor
final class VPNNotifier: NSObject {
    static let shared = VPNNotifier()

    private enum Phase: Equatable {
        case down
        case connecting
        case connected
        case reconnecting
        case disconnecting
    }

    private var lastPhase: Phase?
    private var wasDaemonOnline: Bool?
    private var offlineNoticeTask: Task<Void, Never>?
    private var didPostOfflineNotice = false

    private var isBundledApp: Bool {
        Bundle.main.bundleIdentifier != nil && Bundle.main.bundleURL.pathExtension == "app"
    }

    private override init() {
        super.init()
        guard isBundledApp else { return }
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
        }
    }

    func observe(
        snapshot: RuntimeSnapshot,
        daemonOnline: Bool,
        userInitiatedDisconnect: Bool = false
    ) {
        let phase = Self.phase(for: snapshot, daemonOnline: daemonOnline)
        defer {
            lastPhase = phase
            wasDaemonOnline = daemonOnline
        }

        guard daemonOnline else {
            if wasDaemonOnline == true, let last = lastPhase, Self.isActive(last) {
                scheduleOfflineNotice()
            }
            return
        }

        offlineNoticeTask?.cancel()
        offlineNoticeTask = nil

        if wasDaemonOnline == false {
            if didPostOfflineNotice, phase == .connected {
                post(title: "BossVPN 已恢复连接", body: "VPN 隧道已恢复。")
            }
            didPostOfflineNotice = false
            return
        }

        guard let previous = lastPhase, previous != phase else { return }

        if userInitiatedDisconnect, phase == .down {
            return
        }

        switch (previous, phase) {
        case (.connected, .reconnecting):
            post(title: "BossVPN 连接中断", body: "网络可能已断开，正在自动重连…")
        case (.connecting, .connected):
            post(title: "BossVPN 已连接", body: "VPN 隧道已建立。")
        case (.reconnecting, .connected):
            post(title: "BossVPN 已重新连接", body: "VPN 隧道已恢复。")
        case (.connecting, .down):
            post(
                title: "BossVPN 连接失败",
                body: snapshot.lastError ?? "未能建立 VPN 隧道，已切回本地线路。"
            )
        case (.connected, .down), (.reconnecting, .down):
            post(
                title: "BossVPN 连接已断开",
                body: snapshot.lastError ?? "VPN 隧道已断开，已切回本地线路。"
            )
        default:
            break
        }
    }

    private func scheduleOfflineNotice() {
        guard offlineNoticeTask == nil else { return }
        offlineNoticeTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(5))
            guard !Task.isCancelled, let self else { return }
            guard self.wasDaemonOnline == false else { return }
            self.didPostOfflineNotice = true
            self.post(title: "BossVPN 连接已断开", body: "守护进程已离线，VPN 隧道已断开。")
            self.offlineNoticeTask = nil
        }
    }

    private static func phase(for snapshot: RuntimeSnapshot, daemonOnline: Bool) -> Phase {
        guard daemonOnline else { return .down }
        switch snapshot.status {
        case .vpnReady:
            return .connected
        case .connecting:
            return .connecting
        case .reconnecting:
            return .reconnecting
        case .disconnecting:
            return .disconnecting
        case .localReady, .degraded:
            return .down
        }
    }

    private static func isActive(_ phase: Phase) -> Bool {
        switch phase {
        case .connecting, .connected, .reconnecting:
            return true
        case .down, .disconnecting:
            return false
        }
    }

    private func post(title: String, body: String) {
        guard isBundledApp else { return }
        Task {
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            content.sound = .default
            let request = UNNotificationRequest(
                identifier: "bossvpn-\(UUID().uuidString)",
                content: content,
                trigger: nil
            )
            try? await UNUserNotificationCenter.current().add(request)
        }
    }
}

extension VPNNotifier: UNUserNotificationCenterDelegate {
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound])
    }
}
