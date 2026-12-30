import Darwin
import Foundation

public enum DaemonClientError: Error, LocalizedError, Sendable {
    case socketPathTooLong
    case connectFailed(Int32, String)
    case closed
    case rpcError(String)
    case invalidResponse

    public var errorDescription: String? {
        switch self {
        case .socketPathTooLong:
            return "Unix Socket 路径过长"
        case .connectFailed(let code, let path):
            return "无法连接 BossVPN 守护进程 (\(path)): errno=\(code)"
        case .closed:
            return "与守护进程的连接已断开"
        case .rpcError(let msg):
            return msg
        case .invalidResponse:
            return "守护进程返回了无法解析的响应"
        }
    }
}

public actor DaemonClient {
    public static let defaultSocketPath = "/var/run/bossvpn/daemon.sock"
    public let socketPath: String
    private var nextId: UInt64 = 1
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()

    public init(socketPath: String = DaemonClient.defaultSocketPath) {
        self.socketPath = socketPath
    }

    private func allocId() -> UInt64 {
        let id = nextId
        nextId &+= 1
        return id
    }

    private static func openUnixSocket(path: String) throws -> Int32 {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw DaemonClientError.connectFailed(errno, path)
        }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = path.utf8CString
        let maxLen = MemoryLayout.size(ofValue: addr.sun_path)
        guard bytes.count <= maxLen else {
            Darwin.close(fd)
            throw DaemonClientError.socketPathTooLong
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            for (i, ch) in bytes.enumerated() {
                raw[i] = UInt8(bitPattern: ch)
            }
        }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        let rc = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.connect(fd, sa, len)
            }
        }
        if rc != 0 {
            let err = errno
            Darwin.close(fd)
            throw DaemonClientError.connectFailed(err, path)
        }
        return fd
    }

    private static func writeAll(fd: Int32, data: Data) throws {
        try data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var sent = 0
            while sent < data.count {
                let n = Darwin.write(fd, base.advanced(by: sent), data.count - sent)
                if n <= 0 {
                    throw DaemonClientError.closed
                }
                sent += n
            }
        }
    }

    private static func readLine(fd: Int32, buffer: inout Data) throws -> Data {
        while true {
            if let nl = buffer.firstIndex(of: 0x0A) {
                let line = Data(buffer[..<nl])
                buffer.removeSubrange(...nl)
                return line
            }
            var chunk = [UInt8](repeating: 0, count: 4096)
            let n = Darwin.read(fd, &chunk, chunk.count)
            if n <= 0 {
                throw DaemonClientError.closed
            }
            buffer.append(contentsOf: chunk[..<n])
        }
    }

    public func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        method: String,
        params: P? = nil,
        responseType: R.Type = R.self
    ) throws -> R {
        let fd = try Self.openUnixSocket(path: socketPath)
        defer { Darwin.close(fd) }

        let req = RpcEnvelope(id: allocId(), method: method, params: params)
        var payload = try encoder.encode(req)
        payload.append(0x0A)
        try Self.writeAll(fd: fd, data: payload)

        var buf = Data()
        let line = try Self.readLine(fd: fd, buffer: &buf)
        let resp = try decoder.decode(RpcResponse<R>.self, from: line)
        guard resp.ok else {
            throw DaemonClientError.rpcError(resp.error ?? "未知 RPC 错误")
        }
        guard let result = resp.result else {
            throw DaemonClientError.invalidResponse
        }
        return result
    }

    public func getState() throws -> RuntimeSnapshot {
        try call(method: "getState", params: Optional<EmptyParams>.none, responseType: RuntimeSnapshot.self)
    }

    public func getConfig() throws -> AppConfig {
        try call(method: "getConfig", params: Optional<EmptyParams>.none, responseType: AppConfig.self)
    }

    public func saveConfig(_ config: AppConfig) throws -> RuntimeSnapshot {
        try call(method: "saveConfig", params: SaveConfigParams(config: config), responseType: RuntimeSnapshot.self)
    }

    public func connect(profileId: String?, username: String?, password: String?) throws -> RuntimeSnapshot {
        try call(
            method: "connect",
            params: ConnectParams(profileId: profileId, username: username, password: password),
            responseType: RuntimeSnapshot.self
        )
    }

    public func connectFrp(insecure: Bool) throws -> RuntimeSnapshot {
        try call(method: "connectFrp", params: ["insecure": insecure], responseType: RuntimeSnapshot.self)
    }

    public func disconnect() throws -> RuntimeSnapshot {
        try call(method: "disconnect", params: Optional<EmptyParams>.none, responseType: RuntimeSnapshot.self)
    }

    public func importOvpn(profileId: String, name: String?, content: String, username: String?) throws -> RuntimeSnapshot {
        try call(
            method: "importOvpn",
            params: ImportOvpnParams(profileId: profileId, name: name, content: content, username: username),
            responseType: RuntimeSnapshot.self
        )
    }

    public func addVpnRoute(profileId: String?, cidr: String, note: String?) throws -> RuntimeSnapshot {
        try call(
            method: "addVpnRoute",
            params: AddVpnRouteParams(profileId: profileId, cidr: cidr, note: note),
            responseType: RuntimeSnapshot.self
        )
    }

    public func doctor() throws -> DoctorReport {
        try call(method: "doctor", params: Optional<EmptyParams>.none, responseType: DoctorReport.self)
    }

    public func getFlClashRules() throws -> String {
        try call(method: "getFlClashRules", params: Optional<EmptyParams>.none, responseType: String.self)
    }

    public func getRecentLogs(limit: Int = 200) throws -> [LogEntry] {
        try call(method: "getRecentLogs", params: RecentLogsParams(limit: limit), responseType: [LogEntry].self)
    }

    public nonisolated func subscribeEvents() -> AsyncStream<DaemonEvent> {
        let path = self.socketPath
        return AsyncStream { continuation in
            let worker = Task.detached(priority: .utility) {
                let encoder = JSONEncoder()
                let decoder = JSONDecoder()
                while !Task.isCancelled {
                    do {
                        let fd = try Self.openUnixSocket(path: path)
                        defer { Darwin.close(fd) }

                        let req = RpcEnvelope<EmptyParams>(id: 0, method: "subscribeEvents", params: nil)
                        var payload = try encoder.encode(req)
                        payload.append(0x0A)
                        try Self.writeAll(fd: fd, data: payload)

                        var buffer = Data()
                        // Consume initial RPC ack line
                        _ = try Self.readLine(fd: fd, buffer: &buffer)

                        while !Task.isCancelled {
                            let line = try Self.readLine(fd: fd, buffer: &buffer)
                            if line.isEmpty { continue }
                            if let event = try? decoder.decode(DaemonEvent.self, from: line) {
                                continuation.yield(event)
                            }
                        }
                    } catch {
                        continuation.yield(.stateChanged(.offline))
                        try? await Task.sleep(for: .seconds(2))
                    }
                }
                continuation.finish()
            }
            continuation.onTermination = { _ in
                worker.cancel()
            }
        }
    }
}
