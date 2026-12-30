import Foundation

public enum FrpClient {
    public static let directory = URL(fileURLWithPath: "/Library/Application Support/BossVPN/frp", isDirectory: true)
    public static let tools = ["frp-connect", "frpc", "frp-vpn"]

    public static var isInstalled: Bool {
        tools.allSatisfy { FileManager.default.isExecutableFile(atPath: directory.appendingPathComponent($0).path) }
    }

    public static var hasSession: Bool {
        // The macOS client follows Go's os.UserConfigDir, even though the
        // cross-platform launcher checks ~/.config. Leave session data to FRP.
        hasSession(home: FileManager.default.homeDirectoryForCurrentUser)
    }

    static func hasSession(home: URL) -> Bool {
        let file = home.appendingPathComponent("Library/Application Support/frp-connect/session.json")
        guard let values = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
              values.isRegularFile == true, (values.fileSize ?? 0) > 0 else { return false }
        return FileManager.default.isReadableFile(atPath: file.path)
    }

    public enum LoginError: LocalizedError {
        case invalidFields, unavailable, timeout, certificate, refused, network, missingSession

        public var errorDescription: String? {
            switch self {
            case .invalidFields: return "请输入有效的 FRP 账号和密码。"
            case .unavailable: return "无法启动 FRP，请检查组件是否安装完整。"
            case .timeout: return "登录超时，请检查网络后重试。"
            case .certificate: return "无法验证 FRP 服务器身份。请向管理员核对证书，无需修改密码。"
            case .refused: return "登录未成功，请核对 FRP 账号、密码和账号状态。"
            case .network: return "无法连接 FRP 登录服务，请检查网络。"
            case .missingSession: return "FRP 未保存登录记录，请检查本机用户目录的写入权限。"
            }
        }
    }

    public static func login(username: String, password: String, insecure: Bool) async throws {
        guard isInstalled else { throw LoginError.unavailable }
        let worker = Task.detached(priority: .userInitiated) {
            try runLogin(in: directory, username: username, password: password, insecure: insecure)
        }
        try await worker.value
        guard hasSession else { throw LoginError.missingSession }
    }

    // frp-connect reads two lines from stdin and owns the session. The password never
    // enters command arguments, the environment, privileged IPC, or diagnostic output.
    static func runLogin(in folder: URL, username: String, password: String, insecure: Bool) throws {
        let account = username.trimmingCharacters(in: .whitespacesAndNewlines)
        guard [account, password].allSatisfy({
            !$0.isEmpty && $0.utf8.count <= 1024 && $0.rangeOfCharacter(from: .controlCharacters) == nil
        }) else { throw LoginError.invalidFields }

        let input = Pipe()
        let errors = Pipe()
        let process = Process()
        process.executableURL = folder.appendingPathComponent("frp-connect")
        process.currentDirectoryURL = folder
        process.arguments = insecure ? ["login", "--insecure"] : ["login"]
        process.standardInput = input
        process.standardOutput = FileHandle.nullDevice
        process.standardError = errors
        do {
            // Bounded input fits the pipe before launch, even if the client exits immediately.
            var payload = Data("\(account)\n\(password)\n".utf8)
            defer { payload.resetBytes(in: 0..<payload.count) }
            try input.fileHandleForWriting.write(contentsOf: payload)
            try input.fileHandleForWriting.close()
            try process.run()
        } catch {
            throw LoginError.unavailable
        }
        let deadline = DispatchWorkItem {
            if process.isRunning { process.terminate() }
        }
        DispatchQueue.global().asyncAfter(deadline: .now() + 25, execute: deadline)
        defer { deadline.cancel() }
        let diagnostic = errors.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus != 0 else { return }
        let message = String(decoding: diagnostic, as: UTF8.self).lowercased()
        if message.contains("x509") || message.contains("certificate") { throw LoginError.certificate }
        if process.terminationReason == .uncaughtSignal || message.contains("timeout") { throw LoginError.timeout }
        if message.contains("dial tcp") || message.contains("no such host") { throw LoginError.network }
        throw LoginError.refused
    }
}
