import AppKit
import BossVPNCore
import SwiftUI

extension Notification.Name {
    static let bossVPNOpenMainWindow = Notification.Name("com.bossvpn.openMainWindow")
}

@MainActor
final class BossVPNAppDelegate: NSObject, NSApplicationDelegate {
    weak var store: AppStore?
    private var openMainWindowAction: (@MainActor () -> Void)?
    private var statusBarController: StatusBarController?
    private var isTerminating = false

    func configure(store: AppStore, openMainWindow: @escaping @MainActor () -> Void) {
        self.store = store
        self.openMainWindowAction = openMainWindow
        if statusBarController == nil {
            statusBarController = StatusBarController(store: store) { [weak self] in
                self?.openMainWindow()
            }
        }
    }

    func openMainWindow() {
        statusBarController?.closePopover()
        openMainWindowAction?()
        NSApp.activate(ignoringOtherApps: true)
        for window in NSApp.windows where window.title == "BossVPN" && !(window is NSPanel) {
            if window.isMiniaturized {
                window.deminiaturize(nil)
            }
            window.makeKeyAndOrderFront(nil)
        }
    }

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
        openMainWindow()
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
            MainWindowRootView(store: store, appDelegate: appDelegate)
                .frame(minWidth: 900, minHeight: 680)
                .preferredColorScheme(.dark)
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)
    }
}

private struct MainWindowRootView: View {
    @Bindable var store: AppStore
    let appDelegate: BossVPNAppDelegate
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        MainWindowView(store: store)
            .onAppear {
                appDelegate.configure(store: store) {
                    openWindow(id: "main")
                }
            }
    }
}
