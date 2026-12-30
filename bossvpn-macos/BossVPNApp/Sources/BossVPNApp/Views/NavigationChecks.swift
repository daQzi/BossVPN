import BossVPNCore
import Foundation
import SwiftUI

/// A manual, unauthenticated HEAD request to the current VPN quick link.
/// Keep login redirects visible instead of following them to an unrelated server.
private final class LinkProbe: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    static func check(_ url: URL) async -> String {
        guard let scheme = url.scheme?.lowercased(), ["http", "https"].contains(scheme),
              url.host != nil, url.user == nil, url.password == nil else { return "跳过" }
        let options = URLSessionConfiguration.ephemeral
        options.httpCookieStorage = nil
        options.urlCredentialStorage = nil
        options.timeoutIntervalForResource = 8
        let session = URLSession(configuration: options)
        defer { session.invalidateAndCancel() }
        var request = URLRequest(url: url, timeoutInterval: 6)
        request.httpMethod = "HEAD"
        do {
            let (_, response) = try await session.data(for: request, delegate: LinkProbe())
            guard let code = (response as? HTTPURLResponse)?.statusCode else { return "无 HTTP 响应" }
            switch code {
            case 401, 403: return "\(code) · 需要登录或权限"
            case 300..<400: return "\(code) · 跳转"
            case 405: return "405 · 不支持 HEAD"
            default: return "HTTP \(code)"
            }
        } catch let error as URLError {
            switch error.code {
            case .timedOut: return "超时"
            case .cannotFindHost, .dnsLookupFailed: return "域名解析失败"
            case .cannotConnectToHost: return "无法建立连接"
            default: return error.localizedDescription
            }
        } catch {
            return "检测失败"
        }
    }
}

struct NavigationChecks: View {
    let config: AppConfig
    let mode: VPNMode
    @State private var checking = false
    @State private var results: [String: String] = [:]

    var body: some View {
        let links = config.visibleQuickLinks(for: .vpn)
        if !links.isEmpty {
            JewelPlate {
                VStack(alignment: .leading, spacing: 12) {
                    HStack {
                        JewelSectionHeader(family: .navy, title: "快捷导航 · \(mode.rawValue)")
                        Spacer()
                        SelectorChip(title: checking ? "检测中…" : "检测地址", disabled: checking) {
                            checking = true
                        }
                    }
                    Text("只检查网页是否响应，不验证 Git 拉取或 Maven 下载权限。")
                        .font(JF.Typography.caption)
                        .foregroundStyle(JF.Palette.secondary)
                    ForEach(links) { link in
                        HStack {
                            Text(link.name).font(JF.Typography.body)
                            if let host = config.resolvedQuickLinkURL(link, mode: .vpn)?.host {
                                Text(host).font(JF.Typography.mono).foregroundStyle(JF.Palette.secondary)
                            }
                            Spacer()
                            Text(results[link.id] ?? (checking ? "检测中…" : "未检测"))
                                .font(JF.Typography.meta)
                        }
                        .foregroundStyle(JF.Palette.ink)
                    }
                }
            }
            .onChange(of: config) {
                checking = false
                results = [:]
            }
            .task(id: checking) {
                guard checking else { return }
                results = [:]
                await withTaskGroup(of: (String, String).self) { group in
                    for link in links {
                        guard let url = config.resolvedQuickLinkURL(link, mode: .vpn) else {
                            results[link.id] = "地址无效"
                            continue
                        }
                        group.addTask { (link.id, await LinkProbe.check(url)) }
                    }
                    for await (id, label) in group where !Task.isCancelled {
                        results[id] = label
                    }
                }
                if !Task.isCancelled { checking = false }
            }
        }
    }
}
