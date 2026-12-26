import AppKit
import BossVPNCore
import SwiftUI

extension Notification.Name {
    static let bossVPNOpenMainWindow = Notification.Name("com.bossvpn.openMainWindow")
}

@MainActor
final class BossVPNAppDelegate: NSObject, NSApplicationDelegate {
    weak var store: AppStore?
    private var isTerminating = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if isTerminating {
            return .terminateLater
        }
        if let store,
           !store.isConnectedToDaemon || (
               store.snapshot.activeRoute == .local &&
               store.snapshot.status != .connecting &&
               store.snapshot.status != .reconnecting &&
               store.snapshot.status != .vpnReady
           ) {
            return .terminateNow
        }

        isTerminating = true
        let client = store?.client ?? DaemonClient()
        var replied = false

        let finish: @MainActor () -> Void = {
            guard !replied else { return }
            replied = true
            sender.reply(toApplicationShouldTerminate: true)
        }

        Task { @MainActor in
            if let snap = try? await client.getState(),
               snap.activeRoute == .vpn ||
               snap.status == .vpnReady ||
               snap.status == .connecting ||
               snap.status == .reconnecting {
                _ = try? await client.disconnect()
            }
            finish()
        }

        Task { @MainActor in
            try? await Task.sleep(for: .seconds(6))
            finish()
        }

        return .terminateLater
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            NotificationCenter.default.post(name: .bossVPNOpenMainWindow, object: nil)
        }
        NSApp.activate(ignoringOtherApps: true)
        return true
    }
}

@main
struct BossVPNApp: App {
    @NSApplicationDelegateAdaptor(BossVPNAppDelegate.self) private var appDelegate
    @State private var store = AppStore()

    var body: some Scene {
        // Primary launch scene: opening BossVPN always shows the management panel first.
        Window("BossVPN", id: "main") {
            MainWindowView(store: store)
                .frame(minWidth: 900, minHeight: 680)
                .preferredColorScheme(.dark)
                .onAppear {
                    appDelegate.store = store
                }
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)

        // Persistent status-bar quick action popover (stays alive when the main window closes).
        MenuBarExtra {
            MenuBarView(store: store)
                .preferredColorScheme(.dark)
        } label: {
            MenuBarLabelView(store: store)
        }
        .menuBarExtraStyle(.window)
    }
}

private struct MenuBarLabelView: View {
    @Bindable var store: AppStore
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: store.menuBarIconName)
            Text(store.isConnectedToDaemon ? (store.snapshot.activeRoute == .vpn ? "VPN" : "本地") : "离线")
        }
        .onReceive(NotificationCenter.default.publisher(for: .bossVPNOpenMainWindow)) { _ in
            openWindow(id: "main")
            NSApp.activate(ignoringOtherApps: true)
        }
    }
}
