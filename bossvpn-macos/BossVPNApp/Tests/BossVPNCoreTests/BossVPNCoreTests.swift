import BossVPNCore
import Foundation
import Testing

@Test func configJsonRoundTripAndHostsPreview() throws {
    let rustJson = """
    {
      "schemaVersion": 2,
      "proxy": {
        "httpListen": "127.0.0.1:80",
        "httpsListen": "127.0.0.1:443",
        "enableLocalTls": true,
        "vipPrefix": "127.0.10"
      },
      "endpoints": [
        { "id": "vpn-gw", "name": "VPN 网关", "host": "10.10.1.10", "note": "" },
        { "id": "office-gitlab", "name": "GitLab", "host": "10.10.2.10", "note": "" }
      ],
      "vpn": {
        "activeProfileId": "company-ovpn",
        "connectTimeoutSeconds": 30,
        "disconnectTimeoutSeconds": 15,
        "profiles": [
          {
            "id": "company-ovpn",
            "name": "公司内网",
            "kind": "openvpn-cli",
            "ovpnPath": "/tmp/company.ovpn",
            "username": "alice",
            "keychainService": "com.bossvpn.vpn",
            "openvpnBinary": "/opt/homebrew/opt/openvpn/sbin/openvpn",
            "remoteOverride": null,
            "keepOvpnRoutes": true,
            "customRoutes": [
              { "cidr": "10.10.88.0/24", "note": "test", "enabled": true }
            ]
          }
        ]
      },
      "services": [
        {
          "id": "gitlab",
          "name": "GitLab",
          "enabled": true,
          "domains": ["gitlab.example.internal", "git.example.internal"],
          "tlsDomains": ["git.example.internal"],
          "openUrl": "http://gitlab.example.internal/",
          "local": {
            "upstream": "http://${office-gitlab}:80",
            "pathPrefix": "",
            "overrideHost": "gitlab.example.internal",
            "stripResponseHeaders": ["Strict-Transport-Security"]
          },
          "vpn": {
            "upstream": "http://${vpn-gw}:8900",
            "pathPrefix": "/gitlab",
            "overrideHost": null,
            "stripResponseHeaders": ["Strict-Transport-Security"]
          }
        }
      ],
      "hostAliases": [
        {
          "id": "mysql",
          "name": "MySQL",
          "domain": "mysql.company.local",
          "enabled": true,
          "mode": "direct-hosts",
          "localHost": "10.10.2.30",
          "vpnHost": "10.10.1.30",
          "vip": null,
          "listenPort": null,
          "localTarget": null,
          "vpnTarget": null,
          "note": ""
        },
        {
          "id": "redis",
          "name": "Redis",
          "domain": "redis.company.local",
          "enabled": true,
          "mode": "tcp-proxy",
          "localHost": null,
          "vpnHost": null,
          "vip": "127.0.10.1",
          "listenPort": 6379,
          "localTarget": "10.10.2.31:6379",
          "vpnTarget": "${vpn-gw}:16379",
          "note": ""
        }
      ]
    }
    """

    let data = try #require(rustJson.data(using: .utf8))
    let decoded = try JSONDecoder().decode(AppConfig.self, from: data)
    #expect(decoded.schemaVersion == 2)
    #expect(decoded.endpoints.count == 2)
    #expect(decoded.nextAvailableVip() == "127.0.10.2")
    #expect(decoded.expandTemplate("${vpn-gw}:16379") == "10.10.1.10:16379")

    let localPreview = decoded.hostsPreview(mode: .local)
    #expect(localPreview.contains("127.0.0.1 git.example.internal"))
    #expect(localPreview.contains("10.10.2.30 mysql.company.local"))
    #expect(localPreview.contains("127.0.10.1 redis.company.local"))

    let vpnPreview = decoded.hostsPreview(mode: .vpn)
    #expect(vpnPreview.contains("10.10.1.30 mysql.company.local"))

    let reEncoded = try JSONEncoder().encode(decoded)
    let roundTripped = try JSONDecoder().decode(AppConfig.self, from: reEncoded)
    #expect(roundTripped == decoded)
}

@Test func daemonEventDecoding() throws {
    let eventJson = """
    {"event":"trafficTick","data":{"bytesIn":2048,"bytesOut":1024,"rateInBps":512,"rateOutBps":256}}
    """
    let event = try JSONDecoder().decode(DaemonEvent.self, from: Data(eventJson.utf8))
    if case .trafficTick(let payload) = event {
        #expect(payload.bytesIn == 2048)
        #expect(payload.rateOutBps == 256)
    } else {
        Issue.record("Expected trafficTick event")
    }
}

@Test func connectionModeTracksDaemonAcrossUpgradeAndDisconnect() throws {
    var state = RuntimeSnapshot.offline
    state.status = .vpnReady
    state.activeRoute = .vpn
    let oldDaemon = try JSONEncoder().encode(state)
    let legacy = try JSONDecoder().decode(RuntimeSnapshot.self, from: oldDaemon)
    #expect(legacy.frpActive == nil)
    #expect(legacy.runningMode == .openVPN)
    var fields = try #require(JSONSerialization.jsonObject(with: oldDaemon) as? [String: Any])
    fields["frpActive"] = true
    fields["status"] = "DISCONNECTING"
    fields["activeRoute"] = "local"
    let data = try JSONSerialization.data(withJSONObject: fields)
    var updated = try JSONDecoder().decode(RuntimeSnapshot.self, from: data)
    #expect(updated.runningMode == .frp)
    updated.status = .localReady
    #expect(updated.runningMode == nil)
}

@Test func byteFormatting() {
    #expect(ByteFormatter.formatBytes(512) == "512 B")
    #expect(ByteFormatter.formatBytes(2048) == "2.0 KB")
    #expect(ByteFormatter.formatRate(1024 * 1024) == "1.0 MB/s")
}

@Test func quickLinksFilteringAndDualUrlSwitching() {
    var cfg = AppConfig(
        endpoints: [EndpointVar(id: "vpn-gw", name: "GW", host: "10.10.1.10")],
        quickLinks: [
            QuickLink(id: "gitlab", name: "GitLab", visibility: .always, localUrl: "http://gitlab.example.internal/"),
            QuickLink(id: "nacos", name: "Nacos", visibility: .vpnOnly, localUrl: "http://${vpn-gw}:8848/nacos", vpnUrl: "http://${vpn-gw}:8848/nacos", family: "teal"),
            QuickLink(id: "github", name: "GitHub", visibility: .localOnly, localUrl: "https://github.com/", vpnUrl: nil, family: "navy"),
            QuickLink(id: "docs", name: "Docs", visibility: .always, localUrl: "https://docs.local/", vpnUrl: "http://${vpn-gw}:9000/docs", family: "plum"),
        ]
    )

    let localVisible = cfg.visibleQuickLinks(for: .local)
    #expect(localVisible.map(\.id) == ["gitlab", "github", "docs"])

    let vpnVisible = cfg.visibleQuickLinks(for: .vpn)
    #expect(vpnVisible.map(\.id) == ["gitlab", "nacos", "docs"])

    let allLinks = cfg.visibleQuickLinks(for: .local, includeAll: true)
    #expect(allLinks.count == 4)

    let docs = cfg.quickLinks[3]
    #expect(cfg.resolvedQuickLinkURL(docs, mode: .local)?.absoluteString == "https://docs.local/")
    #expect(cfg.resolvedQuickLinkURL(docs, mode: .vpn)?.absoluteString == "http://10.10.1.10:9000/docs")

    // Fallback when quickLinks empty uses enabled services
    cfg.quickLinks = []
    cfg.services = [
        ServiceRule(id: "nexus", name: "Nexus", enabled: true, domains: ["nexus.example.internal"], openUrl: "http://nexus.example.internal/")
    ]
    #expect(cfg.effectiveQuickLinks().map(\.id) == ["nexus"])
}

@Test func keychainHexEncoding() {
    #expect(KeychainHelper.hexEncode("abc") == "616263")
    #expect(KeychainHelper.hexEncode("p@ss!") == "7040737321")
}

@Test func rulesBundleExportImportPreservesPersonalVpnCredentials() throws {
    let source = AppConfig(
        endpoints: [EndpointVar(id: "gw", name: "Gateway", host: "10.10.0.1")],
        vpn: VpnConfig(
            activeProfileId: "company-ovpn",
            profiles: [
                VpnProfile(
                    id: "company-ovpn",
                    name: "Corp VPN",
                    ovpnPath: "/Users/alice/corp.ovpn",
                    username: "alice",
                    openvpnBinary: "/usr/local/libexec/bossvpn/openvpn",
                    customRoutes: [VpnRouteEntry(cidr: "10.20.0.0/16", note: "staging")]
                )
            ]
        ),
        services: [ServiceRule(id: "jenkins", name: "Jenkins", domains: ["jenkins.example.internal"])],
        hostAliases: [HostAlias(id: "gitlab", name: "GitLab", domain: "gitlab.example.internal", mode: .directHosts, localHost: "${gw}", vpnHost: "${gw}")],
        quickLinks: [QuickLink(id: "gitlab", name: "GitLab", localUrl: "https://gitlab.example.internal/")]
    )

    let exportedJson = try source.exportRulesJSON()
    #expect(!exportedJson.contains("alice"))
    #expect(!exportedJson.contains("corp.ovpn"))

    let target = AppConfig(
        endpoints: [EndpointVar(id: "old", name: "Old", host: "10.99.0.1")],
        vpn: VpnConfig(
            activeProfileId: "company-ovpn",
            profiles: [
                VpnProfile(
                    id: "company-ovpn",
                    name: "My VPN",
                    ovpnPath: "/Users/bob/bob.ovpn",
                    username: "bob",
                    openvpnBinary: "/custom/openvpn",
                    customRoutes: [VpnRouteEntry(cidr: "10.30.0.0/16", note: "mine")]
                )
            ]
        ),
        services: [],
        hostAliases: [],
        quickLinks: []
    )

    let bundle = try AppConfig.decodeRulesBundle(from: Data(exportedJson.utf8))
    let replaced = target.applyingRulesBundle(bundle, replaceExisting: true)
    #expect(replaced.endpoints.map(\.id) == ["gw"])
    #expect(replaced.services.map(\.id) == ["jenkins"])
    #expect(replaced.hostAliases.map(\.id) == ["gitlab"])
    #expect(replaced.quickLinks.map(\.id) == ["gitlab"])
    #expect(replaced.activeProfile()?.username == "bob")
    #expect(replaced.activeProfile()?.ovpnPath == "/Users/bob/bob.ovpn")
    #expect(replaced.activeProfile()?.openvpnBinary == "/custom/openvpn")
    #expect(replaced.activeProfile()?.customRoutes.map(\.cidr) == ["10.20.0.0/16"])

    let merged = target.applyingRulesBundle(bundle, replaceExisting: false)
    #expect(merged.endpoints.map(\.id) == ["old", "gw"])
    #expect(merged.activeProfile()?.customRoutes.map(\.cidr) == ["10.30.0.0/16", "10.20.0.0/16"])

    let fullData = try JSONEncoder().encode(source)
    let fromFull = try AppConfig.decodeRulesBundle(from: fullData)
    let appliedFromFull = target.applyingRulesBundle(fromFull, replaceExisting: true)
    #expect(appliedFromFull.activeProfile()?.username == "bob")
    #expect(appliedFromFull.activeProfile()?.ovpnPath == "/Users/bob/bob.ovpn")
}
