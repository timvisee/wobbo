// A project that someone has twice: one of their own, and the same one of someone else. See `web/src/lib/doubles.ts`.

public struct SameProject: Codable, Sendable, Equatable {
    public let projectId: String
    public let otherId: String
    /** What the other is called, and who it is of. */
    public let name: String
    public let owner: String
    enum CodingKeys: String, CodingKey { case name, owner, projectId = "project_id", otherId = "other_id" }
}

/** What someone should know before they merge them, from what the server says it would do. */
public func describeMerge(_ merged: Fields, owner: String) -> String {
    func count(_ name: String) -> Int { if case .int(let number)? = merged[name] { Int(number) } else { 0 } }
    func some(_ number: Int, _ what: String) -> String { "\(number) \(what)\(number == 1 ? "" : "s")" }
    let moved = count("moved"), same = count("same"), left = count("left"), comments = count("comments"), isOne = moved + comments == 1
    let parts = [moved > 0 ? some(moved, "task") : nil, comments > 0 ? some(comments, "comment") : nil].compactMap { $0 }
    return [
        parts.isEmpty ? nil : "\(parts.joined(separator: " and ")) that \(isOne ? "is" : "are") only in yours will move there, where everyone in it can see \(isOne ? "it" : "them").",
        same > 0 ? "\(some(same, "task")) \(same == 1 ? "is" : "are") in both. Where these differ, the one of \(owner) stays." : nil,
        left > 0 ? "\(some(left, "task")) \(left == 1 ? "isn’t" : "aren’t") in the other anymore and \(left == 1 ? "stays" : "stay") in yours." : nil,
        "Your project then goes to the archive, so nothing is lost.",
    ].compactMap { $0 }.joined(separator: " ")
}
