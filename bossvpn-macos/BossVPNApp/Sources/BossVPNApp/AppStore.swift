import AppKit
import BossVPNCore
import Foundation
import Observation

@MainActor
@Observable
final class AppStore {
    let client = DaemonClient()
    private let notifier = VPNNotifier.shared

    var snapshot: RuntimeSnapshot = .offline
    var config: AppConfig = AppConfig()
    var logs: [LogEntry] = []
    var doctorReport: DoctorReport?
    var flclashRules: String = ""
    var toastMessage: String?
    var toastIsError: Bool = false
    var isConnectedToDaemon: Bool = false
    var isBusy: Bool = false
    var isInstallingDaemon: Bool = false
    var didAutoCheckOnboarding: Bool = false
    var vpnMode: VPNMode = VPNMode(rawValue: UserDefaults.standard.string(forKey: "vpnMode") ?? "") ?? .openVPN {
        didSet { UserDefaults.standard.set(vpnMode.rawValue, forKey: "vpnMode") }
    }
    var frpInstalled = FrpClient.isInstalled
    var hasFrpSession = FrpClient.hasSession
    var selectedTab: MainTab = .overview
    var frpInsecure = false
    var canChangeMode: Bool { snapshot.runningMode == nil && !isBusy && !isInstallingDaemon }

    @ObservationIgnored nonisolated(unsafe) private var eventTask: Task<Void, Never>?
    @ObservationIgnored private var isUserDisconnecting = false

    init() {
        startObserving()
    }

    deinit {
        eventTask?.cancel()
    }

    func startObserving() {
        eventTask?.cancel()
        eventTask = Task { [weak self] in
            guard let self else { return }
            let stream = self.client.subscribeEvents()
            for await event in stream {
                if Task.isCancelled { break }
                switch event {
                case .stateChanged(let snap):
                    let wasOffline = !self.isConnectedToDaemon
                    self.applySnapshot(snap, daemonOnline: !(snap.daemonVersion == "-"))
                    if wasOffline && self.isConnectedToDaemon {
                        await self.refreshAll()
                    }
                case .trafficTick(let t):
                    self.snapshot.bytesIn = t.bytesIn
                    self.snapshot.bytesOut = t.bytesOut
                    self.snapshot.rateInBps = t.rateInBps
                    self.snapshot.rateOutBps = t.rateOutBps
                case .logLine(let entry):
                    self.logs.append(entry)
                    if self.logs.count > 1000 {
                        self.logs.removeFirst(self.logs.count - 1000)
                    }
                case .configReloaded:
                    await self.loadConfig()
                }
            }
        }
    }

    private func applySnapshot(
        _ snap: RuntimeSnapshot,
        daemonOnline: Bool? = nil,
        userInitiatedDisconnect: Bool = false
    ) {
        if snapshot.frpActive != snap.frpActive || snapshot.activeRoute != snap.activeRoute {
            doctorReport = nil
            flclashRules = ""
        }
        snapshot = snap
        if let mode = snap.runningMode, vpnMode != mode { vpnMode = mode }
        if let daemonOnline {
            isConnectedToDaemon = daemonOnline
        }
        notifier.observe(
            snapshot: snap,
            daemonOnline: isConnectedToDaemon,
            userInitiatedDisconnect: userInitiatedDisconnect || isUserDisconnecting
        )
    }

    func refreshAll() async {
        frpInstalled = FrpClient.isInstalled
        hasFrpSession = FrpClient.hasSession
        await loadConfig()
        await loadLogs()
        await runDoctor()
    }

    func loadConfig() async {
        do {
            self.config = try await client.getConfig()
        } catch {
            // Daemon may not be running yet
        }
    }

    func loadLogs() async {
        do {
            self.logs = try await client.getRecentLogs(limit: 300)
        } catch {}
    }

    func hasValidCredentials() -> Bool {
        guard let profile = config.activeProfile(), !profile.username.isEmpty else {
            return false
        }
        let account = KeychainHelper.accountName(profileId: profile.id, username: profile.username)
        return KeychainHelper.readPassword(service: profile.keychainService, account: account) != nil
    }

    func loginAndConnectFrp(username: String, password: String) async throws {
        guard canChangeMode, isConnectedToDaemon, vpnMode == .frp else { return }
        isBusy = true
        defer { isBusy = false }
        try await FrpClient.login(username: username, password: password, insecure: frpInsecure)
        hasFrpSession = true
        UserDefaults.standard.set(username.trimmingCharacters(in: .whitespacesAndNewlines), forKey: "frpUsername")
        guard vpnMode == .frp, snapshot.runningMode == nil, isConnectedToDaemon else { return }
        applySnapshot(try await client.connectFrp(insecure: frpInsecure), daemonOnline: true)
    }

    @discardableResult
    func connect() async -> Bool {
        guard canChangeMode, isConnectedToDaemon else { return false }
        isBusy = true
        defer { isBusy = false }

        if vpnMode == .frp {
            selectedTab = .overview
            guard snapshot.frpActive != nil else {
                showToast("请在「诊断」中更新守护服务以支持 FRP", isError: true)
                return false
            }
            guard FrpClient.isInstalled else {
                showToast("请先在概览安装 FRP 客户端", isError: true)
                return false
            }
            hasFrpSession = FrpClient.hasSession
            guard hasFrpSession else {
                showToast("请在概览登录 FRP 账号", isError: true)
                return false
            }
            do {
                applySnapshot(try await client.connectFrp(insecure: frpInsecure), daemonOnline: true)
                return true
            } catch {
                showToast(error.localizedDescription, isError: true)
                return false
            }
        }

        guard let profile = config.activeProfile(), !profile.ovpnPath.isEmpty else {
            showToast("请先导入或粘贴 .ovpn 配置文件", isError: true)
            return false
        }
        guard !profile.username.isEmpty else {
            showToast("请先在「概览」填写 VPN 用户名并保存密码", isError: true)
            return false
        }
        let account = KeychainHelper.accountName(profileId: profile.id, username: profile.username)
        guard let password = KeychainHelper.readPassword(service: profile.keychainService, account: account),
              !password.isEmpty else {
            showToast("未找到 Keychain 密码，请在「概览」填写并保存账号密码", isError: true)
            return false
        }
        do {
            self.applySnapshot(
                try await client.connect(
                    profileId: profile.id,
                    username: profile.username,
                    password: password
                ),
                daemonOnline: true
            )
            showToast("正在建立 VPN 隧道…", isError: false)
            return true
        } catch {
            showToast("连接失败：\(error.localizedDescription)", isError: true)
            return false
        }
    }

    func disconnect() async {
        guard !isBusy else { return }
        isBusy = true
        isUserDisconnecting = true
        defer {
            isBusy = false
            isUserDisconnecting = false
        }
        do {
            self.applySnapshot(
                try await client.disconnect(),
                daemonOnline: true,
                userInitiatedDisconnect: true
            )
            showToast("已断开 VPN，切回本地线路", isError: false)
        } catch {
            showToast("断开失败：\(error.localizedDescription)", isError: true)
        }
    }

    func saveConfig(_ updated: AppConfig? = nil) async -> Bool {
        let toSave = updated ?? config
        do {
            self.applySnapshot(try await client.saveConfig(toSave))
            self.config = try await client.getConfig()
            showToast("配置已保存并热生效", isError: false)
            return true
        } catch {
            showToast("保存失败：\(error.localizedDescription)", isError: true)
            return false
        }
    }

    func quickAddVpnRoute(cidr: String, note: String) async {
        do {
            self.applySnapshot(
                try await client.addVpnRoute(
                    profileId: config.activeProfile()?.id,
                    cidr: cidr,
                    note: note
                )
            )
            await loadConfig()
            showToast("已添加分流网段 \(cidr)", isError: false)
        } catch {
            showToast("添加网段失败：\(error.localizedDescription)", isError: true)
        }
    }

    func importOvpn(from url: URL, profileName: String?, username: String?) async {
        do {
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped { url.stopAccessingSecurityScopedResource() }
            }
            let content = try String(contentsOf: url, encoding: .utf8)
            let profileId = config.activeProfile()?.id ?? "company-ovpn"
            self.applySnapshot(
                try await client.importOvpn(
                    profileId: profileId,
                    name: profileName,
                    content: content,
                    username: username
                )
            )
            await loadConfig()
            showToast("已导入 .ovpn 配置", isError: false)
        } catch {
            showToast("导入失败：\(error.localizedDescription)", isError: true)
        }
    }

    func runDoctor() async {
        let currentMode = snapshot.runningMode
        do {
            let report = try await client.doctor()
            let rules = try await client.getFlClashRules()
            guard currentMode == snapshot.runningMode else { return }
            self.doctorReport = report
            self.flclashRules = rules
        } catch {
            self.doctorReport = nil
        }
    }

    func installDaemonWithAdminPrompt() async {
        guard canChangeMode else {
            showToast("请先断开 VPN 再更新服务", isError: true)
            return
        }
        guard let resURL = Bundle.main.resourceURL else {
            showToast("找不到应用内置资源目录", isError: true)
            return
        }
        let cliPath = resURL.appendingPathComponent("bin/bossvpn").path
        let daemonPath = resURL.appendingPathComponent("bin/bossvpnd").path
        let fm = FileManager.default
        guard fm.fileExists(atPath: cliPath), fm.fileExists(atPath: daemonPath) else {
            showToast("应用包内缺少 bossvpn/bossvpnd，请重新构建", isError: true)
            return
        }

        isInstallingDaemon = true
        defer { isInstallingDaemon = false }

        let user = NSUserName()
        let result = await runAdminCommand([cliPath, "install-daemon", "--user", user, "--binary", daemonPath])
        if result.0 == 0 {
            showToast("系统服务已安装，正在连接守护进程…", isError: false)
            for _ in 0..<8 {
                if let snap = try? await client.getState() {
                    self.applySnapshot(snap, daemonOnline: true)
                    await self.refreshAll()
                    return
                }
                try? await Task.sleep(for: .milliseconds(500))
            }
        } else if result.1.contains("-128") || result.1.lowercased().contains("cancel") {
            showToast("已取消管理员授权", isError: false)
        } else {
            let detail = result.1.isEmpty ? "exit \(result.0)" : result.1
            showToast("安装失败：\(detail)", isError: true)
        }
    }

    func installFrp(from directory: URL) async {
        guard canChangeMode, let resources = Bundle.main.resourceURL else { return }
        isBusy = true
        defer { isBusy = false }
        let cli = resources.appendingPathComponent("bin/bossvpn")
        // The administrator process doesn't inherit this app's access to the chosen folder.
        let fm = FileManager.default
        let stage = fm.temporaryDirectory.appendingPathComponent("BossVPN-FRP-\(UUID().uuidString)", isDirectory: true)
        defer { try? fm.removeItem(at: stage) }
        do {
            try fm.createDirectory(at: stage, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            for tool in FrpClient.tools {
                let source = directory.appendingPathComponent(tool)
                guard try source.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true else {
                    throw CocoaError(.fileReadCorruptFile)
                }
                try fm.copyItem(at: source, to: stage.appendingPathComponent(tool))
            }
        } catch {
            showToast("无法准备 FRP 组件：\(error.localizedDescription)", isError: true)
            return
        }
        let result = await runAdminCommand([cli.path, "install-frp", stage.path])
        frpInstalled = FrpClient.isInstalled
        if result.0 == 0 && frpInstalled {
            showToast("FRP 已安装，请登录个人账号", isError: false)
        } else {
            showToast(result.1.contains("-128") ? "已取消安装" : "FRP 安装失败：\(result.1)", isError: true)
        }
    }

    private func runAdminCommand(_ arguments: [String]) async -> (Int32, String) {
        func shQuote(_ s: String) -> String {
            "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
        }
        let shellCmd = arguments.map(shQuote).joined(separator: " ")
        let appleScript = """
        on run argv
            do shell script (item 1 of argv) with administrator privileges
        end run
        """

        let result: (Int32, String) = await Task.detached(priority: .userInitiated) {
            let proc = Process()
            proc.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
            proc.arguments = ["-e", appleScript, shellCmd]
            let errPipe = Pipe()
            proc.standardError = errPipe
            proc.standardOutput = FileHandle.nullDevice
            do {
                try proc.run()
                let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
                proc.waitUntilExit()
                let errStr = String(data: errData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                return (proc.terminationStatus, errStr)
            } catch {
                return (1, error.localizedDescription)
            }
        }.value

        return result
    }

    func copyToClipboard(_ text: String, label: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        showToast("已复制\(label)", isError: false)
    }

    func showToast(_ message: String, isError: Bool) {
        self.toastMessage = message
        self.toastIsError = isError
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(4))
            if self?.toastMessage == message {
                self?.toastMessage = nil
            }
        }
    }

    var menuBarIconName: String {
        if !isConnectedToDaemon {
            return "network.slash"
        }
        switch snapshot.status {
        case .vpnReady:
            return "lock.shield.fill"
        case .localReady:
            return "shield"
        case .connecting, .reconnecting, .disconnecting:
            return "arrow.triangle.2.circlepath"
        case .degraded:
            return snapshot.proxyHttpListening ? "shield" : "network.slash"
        }
    }

    var statusLabel: String {
        if !isConnectedToDaemon { return "服务未启动" }
        switch snapshot.status {
        case .vpnReady: return "已连接"
        case .localReady: return "未连接"
        case .connecting: return "连接中…"
        case .reconnecting: return "重连中…"
        case .disconnecting: return "断开中…"
        case .degraded: return snapshot.proxyHttpListening ? "未连接" : "本地代理未就绪"
        }
    }
}
