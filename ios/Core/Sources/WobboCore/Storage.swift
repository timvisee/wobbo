// What is kept on the device, in a folder for each account. Changes that were not
// sent yet are written right away. The rest can be loaded again.

import Foundation
#if canImport(CryptoKit)
import CryptoKit
#else
import Crypto
#endif

/** Someone on a server. The session is kept apart, in the keychain. */
public struct Account: Codable, Equatable, Sendable {
    public var server: String
    public var userId: String
    public var name: String
    public var email: String
    public var session: String?

    public init(server: String, userId: String, name: String, email: String, session: String?) {
        self.server = server
        self.userId = userId
        self.name = name
        self.email = email
        self.session = session
    }

    /** To tell it apart from the others, which can be at another server. */
    public func label(among all: [Account]) -> String {
        all.contains { $0.email == email && $0.key != key } ? "\(email) · \(server.components(separatedBy: "://").last ?? server)" : email
    }

    /** The same for everyone who signs in again. */
    public var key: String { digest("\(server) \(userId)") }
}

private func digest(_ text: String) -> String { SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined() }

public struct Change: Codable, Sendable, Equatable {
    var id: Int64
    var method: String
    var path: String
    var body: JSON?
    /** What was changed, to mention when the server refuses it. */
    public var name: String?
    var at: Int64
}

/** Something that could not be saved, with what was written. */
public struct Problem: Codable, Sendable, Equatable, Identifiable {
    public var id: Int64
    public var text: String
    public var content: String?
}

/** What has to survive, whatever happens to the rest. */
struct Queue: Codable {
    /** Numbers are never used again, as the stored state refers to them. */
    var lastId: Int64 = 0
    var changes: [Change] = []
    var problems: [Problem] = []

    mutating func nextId() -> Int64 {
        lastId += 1
        return lastId
    }
}

/** The state with local changes, up to the last one. The tag is there when it is exactly what the server has. */
struct Stored: Codable, Sendable {
    var data: Snapshot
    var tag: String?
    var lastChange: Int64
}

public struct Storage: Sendable {
    let folder: URL

    public init(folder: URL) { self.folder = folder }

    private func file(_ name: String) -> URL { folder.appendingPathComponent(name) }
    private func loaded(_ name: String) -> URL { folder.appendingPathComponent("loaded/\(digest(name))") }

    func loadQueue() throws -> Queue {
        let file = file("changes.json")
        guard FileManager.default.fileExists(atPath: file.path) else { return Queue() }
        return try JSONDecoder().decode(Queue.self, from: Data(contentsOf: file))
    }
    func save(_ queue: Queue) throws { try write(JSONEncoder().encode(queue), to: file("changes.json")) }

    func loadState() -> Stored? { (try? Data(contentsOf: file("state.json"))).flatMap { try? JSONDecoder().decode(Stored.self, from: $0) } }
    func save(_ state: Stored) throws { try write(JSONEncoder().encode(state), to: file("state.json")) }

    /** Something that isn't part of the state, by its path on the server. */
    func load(_ name: String) -> Data? { try? Data(contentsOf: loaded(name)) }
    func save(_ name: String, _ data: Data) throws { try write(data, to: loaded(name)) }

    /** What can be loaded again. */
    func clearState() {
        try? FileManager.default.removeItem(at: file("state.json"))
        try? FileManager.default.removeItem(at: file("loaded"))
    }
    func clear() { try? FileManager.default.removeItem(at: folder) }

    private func write(_ data: Data, to file: URL) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        // Replaces it at once, so that it's never half written.
        try data.write(to: file, options: .atomic)
    }
}
