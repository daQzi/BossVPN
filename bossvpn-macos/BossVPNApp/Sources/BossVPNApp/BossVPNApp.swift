import AppKit
import SwiftUI

extension Notification.Name {
    static let bossVPNOpenMainWindow = Notification.Name("com.bossvpn.openMainWindow")
}

@MainActor
final class BossVPNAppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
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
