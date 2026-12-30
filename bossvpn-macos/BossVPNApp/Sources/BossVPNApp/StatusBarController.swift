import AppKit
import BossVPNCore
import Observation
import SwiftUI

@MainActor
final class StatusBarController: NSObject, NSPopoverDelegate {
    private let store: AppStore
    private let onOpenMainWindow: @MainActor () -> Void
    private let statusItem: NSStatusItem
    private let popover = NSPopover()
    private var outsideClickMonitor: Any?
    private var isObserving = false
    private var lastClosedAt: Date?

    init(store: AppStore, onOpenMainWindow: @escaping @MainActor () -> Void) {
        self.store = store
        self.onOpenMainWindow = onOpenMainWindow
        self.statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        super.init()

        configureStatusItem()
        configurePopover()
        updateStatusItemAppearance()
        startObservingStore()
    }

    private func configureStatusItem() {
        guard let button = statusItem.button else { return }
        button.imagePosition = .imageLeading
        button.target = self
        button.action = #selector(togglePopover(_:))
        button.sendAction(on: [.leftMouseDown, .rightMouseDown])
    }

    private func configurePopover() {
        popover.behavior = .transient
        popover.animates = true
        popover.appearance = NSAppearance(named: .darkAqua)
        popover.delegate = self

        let menuView = MenuBarView(
            store: store,
            onDismiss: { [weak self] in
                self?.closePopover()
            },
            onOpenMainWindow: { [weak self] in
                self?.closePopover()
                self?.onOpenMainWindow()
            }
        )
        .preferredColorScheme(.dark)

        let hosting = NSHostingController(rootView: menuView)
        hosting.sizingOptions = .preferredContentSize
        popover.contentViewController = hosting
    }

    private func startObservingStore() {
        guard !isObserving else { return }
        isObserving = true
        observeNextChange()
    }

    private func observeNextChange() {
        withObservationTracking {
            _ = store.menuBarIconName
            _ = store.isConnectedToDaemon
            _ = store.snapshot.activeRoute
            _ = store.snapshot.frpActive
        } onChange: { [weak self] in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.updateStatusItemAppearance()
                self.observeNextChange()
            }
        }
    }

    private func updateStatusItemAppearance() {
        guard let button = statusItem.button else { return }
        let symbolConfig = NSImage.SymbolConfiguration(pointSize: 13, weight: .medium)
        let image = NSImage(
            systemSymbolName: store.menuBarIconName,
            accessibilityDescription: "BossVPN"
        )?.withSymbolConfiguration(symbolConfig)
        image?.isTemplate = true
        button.image = image
        button.title = store.isConnectedToDaemon
            ? (store.snapshot.activeRoute == .vpn ? (store.snapshot.frpActive == true ? " FRP" : " VPN") : " 本地")
            : " 离线"
    }

    @objc private func togglePopover(_ sender: Any?) {
        if popover.isShown {
            closePopover()
            return
        }
        if let lastClosedAt, Date().timeIntervalSince(lastClosedAt) < 0.2 {
            return
        }
        showPopover()
    }

    private func showPopover() {
        guard let button = statusItem.button else { return }
        popover.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        popover.contentViewController?.view.window?.makeKey()

        removeOutsideClickMonitor()
        outsideClickMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown]
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.closePopover()
            }
        }
    }

    func closePopover() {
        removeOutsideClickMonitor()
        if popover.isShown {
            popover.performClose(nil)
        }
    }

    private func removeOutsideClickMonitor() {
        if let monitor = outsideClickMonitor {
            NSEvent.removeMonitor(monitor)
            outsideClickMonitor = nil
        }
    }

    nonisolated func popoverDidClose(_ notification: Notification) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.lastClosedAt = Date()
            self.removeOutsideClickMonitor()
        }
    }
}
