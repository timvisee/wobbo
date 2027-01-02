// Links to a page of a Wobbo server. They come from the bar on the website, see
// `web/src/lib/app-link.ts`, from widgets, or from sharing the address of a page.

import Foundation

public struct PageLink: Equatable, Sendable {
    public let server: String
    /** A path on the website. */
    public let page: String
    /** Who opened it there, if that is known. */
    public var user: String?

    public init(server: String, page: String, user: String? = nil) { (self.server, self.page, self.user) = (server, page, user) }

    /** Any page can make one of these, so don't do more than open it. */
    public init?(_ url: URL) {
        guard url.scheme == callbackScheme, url.path == "/open", let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return nil }
        func value(_ name: String) -> String? { items.first { $0.name == name }?.value }
        guard let server = value("server"), place(server) != nil else { return nil }
        self.init(server: server, page: value("page").flatMap { $0.hasPrefix("/") ? $0 : nil } ?? "/", user: value("user"))
    }

    public var url: URL {
        var parts = URLComponents()
        parts.scheme = callbackScheme
        parts.path = "/open"
        parts.queryItems = [URLQueryItem(name: "server", value: server), URLQueryItem(name: "page", value: page)] + (user.map { [URLQueryItem(name: "user", value: $0)] } ?? [])
        // A plus means a space to others.
        parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        return parts.url!
    }

    /** Who to open it for. Someone else on the same server may not have access. */
    public func account(in accounts: [Account], current: String?) -> Account? {
        let there = accounts.filter { place($0.server) == place(server) }
        return user != nil ? there.first { $0.userId == user } : there.first { $0.key == current } ?? there.first
    }
}

/** Apart from HTTPS, as the account decides how to connect. */
private func place(_ address: String) -> String? {
    guard let url = URL(string: address), let scheme = url.scheme?.lowercased(), ["http", "https"].contains(scheme), let host = url.host?.lowercased() else { return nil }
    let port = url.port.flatMap { $0 == (scheme == "http" ? 80 : 443) ? nil : $0 }
    return "\(host) \(port.map(String.init) ?? "")"
}

/** The task that an address is about, if it's one of this server. */
func taskIn(_ url: String, server: String) -> String? {
    guard url.contains("task="), let here = place(server), place(url) == here else { return nil }
    return URLComponents(string: url)?.queryItems?.first { $0.name == "task" }?.value
}

private let pages: Set = ["today", "inbox", "upcoming", "project", "task", "label", "assigned", "waiting", "completed", "plan", "trash", "activity", "statistics"]

/** The page that an address is of, if it's one of this server that the app has. */
func pageIn(_ url: String, server: String) -> String? {
    guard let here = place(server), place(url) == here, let parts = URLComponents(string: url), parts.query == nil else { return nil }
    return parts.path.split(separator: "/").first.map(String.init).map(pages.contains) == true ? parts.percentEncodedPath : nil
}
