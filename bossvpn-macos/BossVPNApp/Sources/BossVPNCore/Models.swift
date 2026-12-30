import Foundation

public enum QuickLinkVisibility: String, Codable, Sendable, CaseIterable {
    case always
    case vpnOnly = "vpn-only"
    case localOnly = "local-only"
}

public struct QuickLink: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var name: String
    public var visibility: QuickLinkVisibility
    public var localUrl: String
    public var vpnUrl: String?
    public var family: String
    public var icon: String
    public var note: String

    public init(
        id: String,
        name: String,
        visibility: QuickLinkVisibility = .always,
        localUrl: String,
        vpnUrl: String? = nil,
        family: String = "violet",
        icon: String = "arrow.up.right",
        note: String = ""
    ) {
        self.id = id
        self.name = name
        self.visibility = visibility
        self.localUrl = localUrl
        self.vpnUrl = vpnUrl
        self.family = family
        self.icon = icon
        self.note = note
    }
}

public struct RulesBundle: Codable, Sendable, Equatable {
    public var bundleVersion: Int
    public var kind: String
    public var exportedAt: String?
    public var endpoints: [EndpointVar]
    public var services: [ServiceRule]
    public var hostAliases: [HostAlias]
    public var quickLinks: [QuickLink]
    public var customRoutes: [VpnRouteEntry]

    enum CodingKeys: String, CodingKey {
        case bundleVersion, kind, exportedAt, endpoints, services, hostAliases, quickLinks, customRoutes
    }

    public init(
        bundleVersion: Int = 1,
        kind: String = "bossvpn-rules",
        exportedAt: String? = nil,
        endpoints: [EndpointVar] = [],
        services: [ServiceRule] = [],
        hostAliases: [HostAlias] = [],
        quickLinks: [QuickLink] = [],
        customRoutes: [VpnRouteEntry] = []
    ) {
        self.bundleVersion = bundleVersion
        self.kind = kind
        self.exportedAt = exportedAt
        self.endpoints = endpoints
        self.services = services
        self.hostAliases = hostAliases
        self.quickLinks = quickLinks
        self.customRoutes = customRoutes
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.bundleVersion = try c.decodeIfPresent(Int.self, forKey: .bundleVersion) ?? 1
        self.kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "bossvpn-rules"
        self.exportedAt = try c.decodeIfPresent(String.self, forKey: .exportedAt)
        self.endpoints = try c.decodeIfPresent([EndpointVar].self, forKey: .endpoints) ?? []
        self.services = try c.decodeIfPresent([ServiceRule].self, forKey: .services) ?? []
        self.hostAliases = try c.decodeIfPresent([HostAlias].self, forKey: .hostAliases) ?? []
        self.quickLinks = try c.decodeIfPresent([QuickLink].self, forKey: .quickLinks) ?? []
        self.customRoutes = try c.decodeIfPresent([VpnRouteEntry].self, forKey: .customRoutes) ?? []
    }
}

public struct AppConfig: Codable, Sendable, Equatable {
    public var schemaVersion: Int
    public var proxy: ProxyConfig
    public var endpoints: [EndpointVar]
    public var vpn: VpnConfig
    public var services: [ServiceRule]
    public var hostAliases: [HostAlias]
    public var quickLinks: [QuickLink]

    enum CodingKeys: String, CodingKey {
        case schemaVersion, proxy, endpoints, vpn, services, hostAliases, quickLinks
    }

    public init(
        schemaVersion: Int = 2,
        proxy: ProxyConfig = ProxyConfig(),
        endpoints: [EndpointVar] = [],
        vpn: VpnConfig = VpnConfig(),
        services: [ServiceRule] = [],
        hostAliases: [HostAlias] = [],
        quickLinks: [QuickLink] = []
    ) {
        self.schemaVersion = schemaVersion
        self.proxy = proxy
        self.endpoints = endpoints
        self.vpn = vpn
        self.services = services
        self.hostAliases = hostAliases
        self.quickLinks = quickLinks
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.schemaVersion = try c.decode(Int.self, forKey: .schemaVersion)
        self.proxy = try c.decode(ProxyConfig.self, forKey: .proxy)
        self.endpoints = try c.decodeIfPresent([EndpointVar].self, forKey: .endpoints) ?? []
        self.vpn = try c.decode(VpnConfig.self, forKey: .vpn)
        self.services = try c.decodeIfPresent([ServiceRule].self, forKey: .services) ?? []
        self.hostAliases = try c.decodeIfPresent([HostAlias].self, forKey: .hostAliases) ?? []
        self.quickLinks = try c.decodeIfPresent([QuickLink].self, forKey: .quickLinks) ?? []
    }

    public func exportRulesBundle() -> RulesBundle {
        let formatter = ISO8601DateFormatter()
        let routes = activeProfile()?.customRoutes ?? []
        return RulesBundle(
            bundleVersion: 1,
            kind: "bossvpn-rules",
            exportedAt: formatter.string(from: Date()),
            endpoints: endpoints,
            services: services,
            hostAliases: hostAliases,
            quickLinks: effectiveQuickLinks(),
            customRoutes: routes
        )
    }

    public func exportRulesJSON() throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(exportRulesBundle())
        return String(decoding: data, as: UTF8.self)
    }

    public static func decodeRulesBundle(from data: Data) throws -> RulesBundle {
        let rawObj = try JSONSerialization.jsonObject(with: data)
        guard let dict = rawObj as? [String: Any] else {
            throw DecodingError.dataCorrupted(
                DecodingError.Context(codingPath: [], debugDescription: "规则文件必须是 JSON 对象")
            )
        }
        let decoder = JSONDecoder()
        if (dict["kind"] as? String) == "bossvpn-rules" || dict["vpn"] == nil {
            return try decoder.decode(RulesBundle.self, from: data)
        }
        let fullConfig = try decoder.decode(AppConfig.self, from: data)
        return fullConfig.exportRulesBundle()
    }

    public func applyingRulesBundle(_ bundle: RulesBundle, replaceExisting: Bool) -> AppConfig {
        var updated = self
        if replaceExisting {
            updated.endpoints = bundle.endpoints
            updated.services = bundle.services
            updated.hostAliases = bundle.hostAliases
            updated.quickLinks = bundle.quickLinks
            if let idx = updated.vpn.profiles.firstIndex(where: { $0.id == updated.vpn.activeProfileId }) {
                updated.vpn.profiles[idx].customRoutes = bundle.customRoutes
            }
        } else {
            for ep in bundle.endpoints {
                if let i = updated.endpoints.firstIndex(where: { $0.id == ep.id }) {
                    updated.endpoints[i] = ep
                } else {
                    updated.endpoints.append(ep)
                }
            }
            for svc in bundle.services {
                if let i = updated.services.firstIndex(where: { $0.id == svc.id }) {
                    updated.services[i] = svc
                } else {
                    updated.services.append(svc)
                }
            }
            for alias in bundle.hostAliases {
                if let i = updated.hostAliases.firstIndex(where: { $0.id == alias.id }) {
                    updated.hostAliases[i] = alias
                } else {
                    updated.hostAliases.append(alias)
                }
            }
            if updated.quickLinks.isEmpty {
                updated.quickLinks = updated.effectiveQuickLinks()
            }
            for link in bundle.quickLinks {
                if let i = updated.quickLinks.firstIndex(where: { $0.id == link.id }) {
                    updated.quickLinks[i] = link
                } else {
                    updated.quickLinks.append(link)
                }
            }
            if let idx = updated.vpn.profiles.firstIndex(where: { $0.id == updated.vpn.activeProfileId }) {
                var existingRoutes = updated.vpn.profiles[idx].customRoutes
                for route in bundle.customRoutes {
                    if !existingRoutes.contains(where: { $0.cidr == route.cidr }) {
                        existingRoutes.append(route)
                    }
                }
                updated.vpn.profiles[idx].customRoutes = existingRoutes
            }
        }
        return updated
    }

    public func effectiveQuickLinks() -> [QuickLink] {
        if !quickLinks.isEmpty {
            return quickLinks
        }
        return services.enumerated().compactMap { idx, svc in
            guard svc.enabled, let openUrl = svc.openUrl, !openUrl.isEmpty else { return nil }
            return QuickLink(
                id: svc.id,
                name: svc.name,
                visibility: .always,
                localUrl: openUrl,
                vpnUrl: nil,
                family: idx.isMultiple(of: 2) ? "violet" : "navy",
                icon: svc.id == "nexus" ? "cube.box" : "arrow.up.right",
                note: ""
            )
        }
    }

    public func visibleQuickLinks(for mode: RouteMode, includeAll: Bool = false) -> [QuickLink] {
        let all = effectiveQuickLinks()
        if includeAll {
            return all
        }
        return all.filter { link in
            switch link.visibility {
            case .always: return true
            case .vpnOnly: return mode == .vpn
            case .localOnly: return mode == .local
            }
        }
    }

    public func resolvedQuickLinkURL(_ link: QuickLink, mode: RouteMode) -> URL? {
        let chosen: String
        if mode == .vpn, let vpn = link.vpnUrl, !vpn.trimmingCharacters(in: .whitespaces).isEmpty {
            chosen = vpn
        } else {
            chosen = link.localUrl
        }
        let expanded = expandTemplate(chosen.trimmingCharacters(in: .whitespaces))
        return URL(string: expanded)
    }

    public func activeProfile() -> VpnProfile? {
        vpn.profiles.first { $0.id == vpn.activeProfileId }
    }

    public mutating func updateActiveProfile(_ update: (inout VpnProfile) -> Void) {
        guard let idx = vpn.profiles.firstIndex(where: { $0.id == vpn.activeProfileId }) else {
            return
        }
        update(&vpn.profiles[idx])
    }

    public func nextAvailableVip() -> String {
        let used = Set(hostAliases.compactMap(\.vip))
        for octet in 1...254 {
            let candidate = "\(proxy.vipPrefix).\(octet)"
            if !used.contains(candidate) {
                return candidate
            }
        }
        return "\(proxy.vipPrefix).1"
    }

    public func expandTemplate(_ input: String) -> String {
        var result = input
        for ep in endpoints {
            result = result.replacingOccurrences(of: "${\(ep.id)}", with: ep.host)
        }
        return result
    }

    public func hostsPreview(mode: RouteMode) -> String {
        var lines: [String] = ["# BEGIN BOSSVPN HOSTS"]
        for svc in services where svc.enabled {
            for domain in svc.domains {
                lines.append("127.0.0.1 \(domain)")
            }
        }
        for alias in hostAliases where alias.enabled {
            switch alias.mode {
            case .directHosts:
                let raw = mode == .local ? alias.localHost : (alias.vpnHost ?? alias.localHost)
                if let r = raw, !r.isEmpty {
                    lines.append("\(expandTemplate(r)) \(alias.domain)")
                }
            case .tcpProxy:
                if let vip = alias.vip, !vip.isEmpty {
                    lines.append("\(vip) \(alias.domain)")
                }
            }
        }
        lines.append("# END BOSSVPN HOSTS")
        return lines.joined(separator: "\n")
    }
}

public struct ProxyConfig: Codable, Sendable, Equatable {
    public var httpListen: String
    public var httpsListen: String
    public var enableLocalTls: Bool
    public var vipPrefix: String

    public init(
        httpListen: String = "127.0.0.1:80",
        httpsListen: String = "127.0.0.1:443",
        enableLocalTls: Bool = true,
        vipPrefix: String = "127.0.10"
    ) {
        self.httpListen = httpListen
        self.httpsListen = httpsListen
        self.enableLocalTls = enableLocalTls
        self.vipPrefix = vipPrefix
    }
}

public struct EndpointVar: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var name: String
    public var host: String
    public var note: String

    public init(id: String, name: String, host: String, note: String = "") {
        self.id = id
        self.name = name
        self.host = host
        self.note = note
    }
}

public struct VpnConfig: Codable, Sendable, Equatable {
    public var activeProfileId: String
    public var connectTimeoutSeconds: Int
    public var disconnectTimeoutSeconds: Int
    public var profiles: [VpnProfile]

    public init(
        activeProfileId: String = "",
        connectTimeoutSeconds: Int = 30,
        disconnectTimeoutSeconds: Int = 15,
        profiles: [VpnProfile] = []
    ) {
        self.activeProfileId = activeProfileId
        self.connectTimeoutSeconds = connectTimeoutSeconds
        self.disconnectTimeoutSeconds = disconnectTimeoutSeconds
        self.profiles = profiles
    }
}

public enum VpnKind: String, Codable, Sendable, CaseIterable {
    case openvpnCli = "openvpn-cli"
    case wireguard = "wireguard"
    case easytier = "easytier"
}

public struct RemoteOverride: Codable, Sendable, Equatable {
    public var host: String
    public var port: Int
    public var proto: String

    public init(host: String, port: Int, proto: String = "udp") {
        self.host = host
        self.port = port
        self.proto = proto
    }
}

public struct VpnRouteEntry: Codable, Sendable, Equatable, Identifiable {
    public var id: String { cidr }
    public var cidr: String
    public var note: String
    public var enabled: Bool

    public init(cidr: String, note: String = "", enabled: Bool = true) {
        self.cidr = cidr
        self.note = note
        self.enabled = enabled
    }
}

public struct VpnProfile: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var name: String
    public var kind: VpnKind
    public var ovpnPath: String
    public var username: String
    public var keychainService: String
    public var openvpnBinary: String
    public var remoteOverride: RemoteOverride?
    public var keepOvpnRoutes: Bool
    public var customRoutes: [VpnRouteEntry]

    public init(
        id: String,
        name: String,
        kind: VpnKind = .openvpnCli,
        ovpnPath: String = "",
        username: String = "",
        keychainService: String = "com.bossvpn.vpn",
        openvpnBinary: String = "/opt/homebrew/opt/openvpn/sbin/openvpn",
        remoteOverride: RemoteOverride? = nil,
        keepOvpnRoutes: Bool = true,
        customRoutes: [VpnRouteEntry] = []
    ) {
        self.id = id
        self.name = name
        self.kind = kind
        self.ovpnPath = ovpnPath
        self.username = username
        self.keychainService = keychainService
        self.openvpnBinary = openvpnBinary
        self.remoteOverride = remoteOverride
        self.keepOvpnRoutes = keepOvpnRoutes
        self.customRoutes = customRoutes
    }
}

public struct ServiceRule: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var name: String
    public var enabled: Bool
    public var domains: [String]
    public var tlsDomains: [String]
    public var openUrl: String?
    public var local: HttpRouteTarget
    public var vpn: HttpRouteTarget

    public init(
        id: String,
        name: String,
        enabled: Bool = true,
        domains: [String] = [],
        tlsDomains: [String] = [],
        openUrl: String? = nil,
        local: HttpRouteTarget = HttpRouteTarget(upstream: "http://"),
        vpn: HttpRouteTarget = HttpRouteTarget(upstream: "http://")
    ) {
        self.id = id
        self.name = name
        self.enabled = enabled
        self.domains = domains
        self.tlsDomains = tlsDomains
        self.openUrl = openUrl
        self.local = local
        self.vpn = vpn
    }
}

public struct HttpRouteTarget: Codable, Sendable, Equatable {
    public var upstream: String
    public var pathPrefix: String
    public var overrideHost: String?
    public var stripResponseHeaders: [String]

    public init(
        upstream: String,
        pathPrefix: String = "",
        overrideHost: String? = nil,
        stripResponseHeaders: [String] = []
    ) {
        self.upstream = upstream
        self.pathPrefix = pathPrefix
        self.overrideHost = overrideHost
        self.stripResponseHeaders = stripResponseHeaders
    }
}

public enum HostAliasMode: String, Codable, Sendable, CaseIterable {
    case directHosts = "direct-hosts"
    case tcpProxy = "tcp-proxy"
}

public struct HostAlias: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var name: String
    public var domain: String
    public var enabled: Bool
    public var mode: HostAliasMode
    public var localHost: String?
    public var vpnHost: String?
    public var vip: String?
    public var listenPort: Int?
    public var localTarget: String?
    public var vpnTarget: String?
    public var note: String

    public init(
        id: String,
        name: String,
        domain: String,
        enabled: Bool = true,
        mode: HostAliasMode = .directHosts,
        localHost: String? = nil,
        vpnHost: String? = nil,
        vip: String? = nil,
        listenPort: Int? = nil,
        localTarget: String? = nil,
        vpnTarget: String? = nil,
        note: String = ""
    ) {
        self.id = id
        self.name = name
        self.domain = domain
        self.enabled = enabled
        self.mode = mode
        self.localHost = localHost
        self.vpnHost = vpnHost
        self.vip = vip
        self.listenPort = listenPort
        self.localTarget = localTarget
        self.vpnTarget = vpnTarget
        self.note = note
    }
}

public enum RouteMode: String, Codable, Sendable {
    case local
    case vpn
}

public enum VPNMode: String, CaseIterable, Sendable {
    case openVPN = "OpenVPN"
    case frp = "FRP VPN"
}

public enum DaemonStatus: String, Codable, Sendable {
    case localReady = "LOCAL_READY"
    case connecting = "CONNECTING"
    case vpnReady = "VPN_READY"
    case reconnecting = "RECONNECTING"
    case disconnecting = "DISCONNECTING"
    case degraded = "DEGRADED"
}

public struct UncoveredTarget: Codable, Sendable, Equatable, Identifiable {
    public var id: String { "\(ip)|\(sourceLabel)" }
    public var ip: String
    public var sourceLabel: String
    public var suggestedCidr24: String
    public var suggestedCidr32: String
}

public struct RuntimeSnapshot: Codable, Sendable, Equatable {
    // A missing field identifies an older daemon which only supports OpenVPN.
    public var frpActive: Bool?
    public var runningMode: VPNMode? {
        switch status {
        case .connecting, .vpnReady, .reconnecting, .disconnecting:
            return frpActive == true ? .frp : .openVPN
        case .degraded, .localReady:
            return nil
        }
    }

    public var status: DaemonStatus
    public var activeRoute: RouteMode
    public var activeProfileId: String?
    public var tunnelIp: String?
    public var utunInterface: String?
    public var connectedSinceEpoch: Int64?
    public var bytesIn: UInt64
    public var bytesOut: UInt64
    public var rateInBps: UInt64
    public var rateOutBps: UInt64
    public var lastError: String?
    public var ovpnRoutes: [String]
    public var effectiveVpnRoutes: [String]
    public var uncoveredTargets: [UncoveredTarget]
    public var proxyHttpListening: Bool
    public var proxyHttpsListening: Bool
    public var tcpListeners: Int
    public var hostsSynced: Bool
    public var daemonVersion: String

    public static let offline = RuntimeSnapshot(
        status: .degraded,
        activeRoute: .local,
        activeProfileId: nil,
        tunnelIp: nil,
        utunInterface: nil,
        connectedSinceEpoch: nil,
        bytesIn: 0,
        bytesOut: 0,
        rateInBps: 0,
        rateOutBps: 0,
        lastError: "守护进程未运行",
        ovpnRoutes: [],
        effectiveVpnRoutes: [],
        uncoveredTargets: [],
        proxyHttpListening: false,
        proxyHttpsListening: false,
        tcpListeners: 0,
        hostsSynced: false,
        daemonVersion: "-"
    )
}

public enum LogSource: String, Codable, Sendable {
    case daemon
    case openvpn
    case proxy
    case hosts
}

public enum LogLevel: String, Codable, Sendable {
    case debug
    case info
    case warn
    case error
}

public struct LogEntry: Codable, Sendable, Equatable, Identifiable {
    public let id = UUID()
    public var source: LogSource
    public var level: LogLevel
    public var ts: String
    public var line: String

    enum CodingKeys: String, CodingKey {
        case source, level, ts, line
    }

    public init(source: LogSource, level: LogLevel, ts: String, line: String) {
        self.source = source
        self.level = level
        self.ts = ts
        self.line = line
    }
}

public enum DoctorStatus: String, Codable, Sendable {
    case pass
    case warn
    case fail
}

public struct DoctorCheck: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var title: String
    public var status: DoctorStatus
    public var detail: String
    public var fixHint: String?
}

public struct DoctorReport: Codable, Sendable, Equatable {
    public var generatedAt: String
    public var checks: [DoctorCheck]
}

public struct TrafficPayload: Codable, Sendable, Equatable {
    public var bytesIn: UInt64
    public var bytesOut: UInt64
    public var rateInBps: UInt64
    public var rateOutBps: UInt64
}

public enum DaemonEvent: Sendable {
    case stateChanged(RuntimeSnapshot)
    case trafficTick(TrafficPayload)
    case logLine(LogEntry)
    case configReloaded
}

extension DaemonEvent: Decodable {
    enum CodingKeys: String, CodingKey {
        case event, data
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let eventType = try container.decode(String.self, forKey: .event)
        switch eventType {
        case "stateChanged":
            let snap = try container.decode(RuntimeSnapshot.self, forKey: .data)
            self = .stateChanged(snap)
        case "trafficTick":
            let traffic = try container.decode(TrafficPayload.self, forKey: .data)
            self = .trafficTick(traffic)
        case "logLine":
            let entry = try container.decode(LogEntry.self, forKey: .data)
            self = .logLine(entry)
        case "configReloaded":
            self = .configReloaded
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .event,
                in: container,
                debugDescription: "Unknown daemon event: \(eventType)"
            )
        }
    }
}

public struct RpcEnvelope<P: Encodable & Sendable>: Encodable, Sendable {
    public let id: UInt64
    public let method: String
    public let params: P?

    public init(id: UInt64, method: String, params: P? = nil) {
        self.id = id
        self.method = method
        self.params = params
    }
}

public struct EmptyParams: Encodable, Sendable {
    public init() {}
}

public struct ConnectParams: Encodable, Sendable {
    public let profileId: String?
    public let username: String?
    public let password: String?

    public init(profileId: String?, username: String?, password: String?) {
        self.profileId = profileId
        self.username = username
        self.password = password
    }
}

public struct SaveConfigParams: Encodable, Sendable {
    public let config: AppConfig

    public init(config: AppConfig) {
        self.config = config
    }
}

public struct ImportOvpnParams: Encodable, Sendable {
    public let profileId: String
    public let name: String?
    public let content: String
    public let username: String?

    public init(profileId: String, name: String?, content: String, username: String?) {
        self.profileId = profileId
        self.name = name
        self.content = content
        self.username = username
    }
}

public struct AddVpnRouteParams: Encodable, Sendable {
    public let profileId: String?
    public let cidr: String
    public let note: String?

    public init(profileId: String?, cidr: String, note: String?) {
        self.profileId = profileId
        self.cidr = cidr
        self.note = note
    }
}

public struct RecentLogsParams: Encodable, Sendable {
    public let limit: Int

    public init(limit: Int) {
        self.limit = limit
    }
}

public struct RpcResponse<R: Decodable & Sendable>: Decodable, Sendable {
    public let id: UInt64
    public let ok: Bool
    public let result: R?
    public let error: String?
}

public enum ByteFormatter {
    public static func formatRate(_ bytesPerSec: UInt64) -> String {
        "\(formatBytes(bytesPerSec))/s"
    }

    public static func formatBytes(_ bytes: UInt64) -> String {
        let value = Double(bytes)
        if value < 1024 {
            return "\(bytes) B"
        } else if value < 1024 * 1024 {
            return String(format: "%.1f KB", value / 1024)
        } else if value < 1024 * 1024 * 1024 {
            return String(format: "%.1f MB", value / (1024 * 1024))
        } else {
            return String(format: "%.2f GB", value / (1024 * 1024 * 1024))
        }
    }
}
