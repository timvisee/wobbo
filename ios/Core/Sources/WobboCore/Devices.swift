// Where someone is signed in, see `web/src/lib/device.ts`.

import Foundation

public struct Session: Codable, Sendable, Identifiable {
    public let id: String
    public let userAgent: String
    public let createdAt: Int64
    public let lastUsedAt: Int64
    public let current: Bool
    enum CodingKeys: String, CodingKey { case id, current, userAgent = "user_agent", createdAt = "created_at", lastUsedAt = "last_used_at" }
}

// The order matters, as most also claim to be some of the others.
private let browsers = [
    ("Edg(e|A|iOS)?/", "Edge"), ("OPR/|Opera", "Opera"), ("Vivaldi/", "Vivaldi"), ("SamsungBrowser/", "Samsung Internet"), ("Firefox/|FxiOS/", "Firefox"), ("Chrome/|CriOS/|Chromium/", "Chrome"), ("Safari/", "Safari"),
]
private let systems = [("iPhone|iPod", "iPhone"), ("iPad", "iPad"), ("Android", "Android"), ("Windows", "Windows"), ("Mac OS X|Macintosh", "Mac"), ("CrOS", "ChromeOS"), ("Linux|X11", "Linux")]

/** The name of a device, and whether it's one to carry around. */
public func describeDevice(_ agent: String) -> (name: String, isMobile: Bool) {
    // Our own, such as `Wobbo/1.0 (Android 16; Pixel 9)`.
    if agent.range(of: #"^Wobbo/\S+ \((Android|iOS) [^;)]*; [^)]+\)"#, options: .regularExpression) != nil, let start = agent.range(of: "; "), let end = agent.firstIndex(of: ")") { return ("Wobbo app on \(agent[start.upperBound..<end])", true) }
    func find(_ list: [(String, String)]) -> String? { list.first { agent.range(of: $0.0, options: .regularExpression) != nil }?.1 }
    let system = find(systems), name = [find(browsers), system].compactMap { $0 }.joined(separator: " on ")
    let other = agent.split(maxSplits: 1, omittingEmptySubsequences: false) { $0 == "/" || $0 == " " }.first.map(String.init) ?? ""
    return (name.isEmpty ? other.isEmpty ? "Unknown device" : other : name, ["iPhone", "iPad", "Android"].contains(system))
}
