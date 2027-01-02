// People in projects, who take turns, and links for others. Labels are here too.

import Foundation

public struct Invite: Decodable, Sendable, Identifiable {
    public let token: String
    public let expiresAt: Int64
    public let maxUses: Int
    public let uses: Int
    public var id: String { token }
    enum CodingKeys: String, CodingKey { case token, uses, expiresAt = "expires_at", maxUses = "max_uses" }
}

/** What people with a link can do. */
public struct Can: Codable, Equatable, Sendable {
    public var view = false, add = false, change = false, complete = false, clear = false, done = false

    public static let presets: [(name: String, icon: String, about: String, can: Can)] = [
        ("Look only", "eye", "See tasks", Can(view: true, done: true)), ("Shopping list", "checkmark", "Add and check off", Can(view: true, add: true, complete: true, done: true)),
        ("Drop box", "tray", "Add without seeing", Can(add: true, done: true)), ("Everything", "pencil", "Also change and clean up", Can(view: true, add: true, change: true, complete: true, clear: true, done: true)),
    ]

    /** Without seeing tasks, it makes no difference whether that is without completed ones. */
    public func isSame(_ other: Can) -> Bool {
        var (a, b) = (self, other)
        if !a.view, !b.view { (a.done, b.done) = (true, true) }
        return a == b
    }

    public var text: String {
        if !view { return "Only add tasks, without seeing any" }
        let words = ["See", add ? "add" : nil, complete ? "check off" : nil, change ? "change" : nil, clear ? "delete checked off" : nil].compactMap { $0 }
        return (words.count < 2 ? words[0] : "\(words.dropLast().joined(separator: ", ")) and \(words.last!)") + " tasks" + (done ? "" : ", without those checked off")
    }
    public var fields: Fields { ["view": .bool(view), "add": .bool(add), "change": .bool(change), "complete": .bool(complete), "clear": .bool(clear), "done": .bool(done)] }
}

public struct GuestLink: Decodable, Sendable, Identifiable {
    public let id: String
    public let token: String
    public let name: String
    public let can: Can
    public let hasPassword: Bool
    public let enabled: Bool
    public let expiresAt: Int64?
    public let lastUsedAt: Int64?
    public var expired: Bool { expiresAt.map { $0 < now() } ?? false }
    enum CodingKeys: String, CodingKey { case id, token, name, can, enabled, hasPassword = "has_password", expiresAt = "expires_at", lastUsedAt = "last_used_at" }
}

/** Everyone who takes turns with a task, in order. Empty when it doesn't apply. */
public func turnsOf(_ task: Task, members: [Member]) -> [Member] {
    let people = task.recurrence == nil ? [] : task.turns.compactMap { id in members.first { $0.id == id } }
    return people.count > 1 ? people : []
}

/** As the server takes them, without spaces. */
public func cleanLabel(_ text: String) -> String { text.replacingOccurrences(of: "@", with: "").split(whereSeparator: \.isWhitespace).joined(separator: "-") }

extension Space {
    public func removeMember(_ project: Project, _ id: String) {
        change("DELETE", "/projects/\(project.id)/members/\(id)") { data in
            if id == data.user?.id { return data.withoutProject(project.id) }
            var left = data
            left.members[project.id]?.removeAll { $0.id == id }
            return left.mapTasks { task in
                guard task.projectId == project.id else { return }
                if task.assigneeId == id { task.assigneeId = task.turns.isEmpty ? nil : task.turns[((task.turns.firstIndex(of: id) ?? -1) + 1) % task.turns.count] }
                task.turns = left.keepMembers(task.turns, project.id)
            }
        }
    }

    /** Who takes turns, in order, and how it repeats if it didn't yet. */
    public func setTurns(_ task: Task, _ turns: [String], repeating rule: String? = nil) {
        var input: Fields = ["turns": JSON(turns)]
        if let first = turns.first, !turns.contains(task.assigneeId ?? "") { input["assignee_id"] = .string(first) }
        if let rule, task.recurrence == nil { input.merge(["recurrence": .string(rule), "due_date": .string(task.dueDate ?? state.today), "due_time": JSON(task.dueTime)]) { $1 } }
        update(task, input)
    }

    /** Pass a task on to who is next, without completing it. */
    public func skipTurn(_ task: Task) {
        guard let next = nextTurn(task, members: state.members(of: task.projectId)) else { return }
        update(task, ["assignee_id": .string(next.id)])
        tell("Passed on to \(next.name)") { [weak self] in self?.update(task, ["assignee_id": JSON(task.assigneeId)]) }
    }

    /** Save a label, perhaps with another name. */
    public func saveLabel(_ name: String, color: String, favorite: Bool, previous: String? = nil) {
        // The other one stays as it is when both become the same.
        let other = name == previous ? nil : state.label(name), color = previous == nil ? color : other?.color ?? color, favorite = previous == nil ? favorite : other?.favorite ?? favorite
        var body: Fields = ["name": .string(name), "color": .string(color), "favorite": .bool(favorite)]
        if let previous { body["previous"] = .string(previous) }
        change("PUT", "/labels", body, name: "@\(name)") { before in
            var data = before
            data.labels.removeAll { $0.name == name || $0.name == previous }
            data.labels.append(TaskLabel(name: name, color: color, favorite: favorite))
            guard let previous, previous != name else { return data }
            return data.mapTasks { task in if task.labels.contains(previous) { task.labels = Set(task.labels.map { $0 == previous ? name : $0 }).sorted() } }
        }
    }

    public func deleteLabel(_ name: String) {
        change("DELETE", "/labels", ["name": .string(name)]) { before in
            var data = before
            data.labels.removeAll { $0.name == name }
            return data.mapTasks { $0.labels.removeAll { $0 == name } }
        }
        tell("Label deleted")
    }

    /** Move a task on a board: into a column, and before another one if the order is by hand. */
    public func place(_ id: String, _ input: Fields, before other: String? = nil, in column: [Task], sorted: Bool) {
        guard let task = state.task(id) else { return }
        let fields: Fields = ["section_id": JSON(task.sectionId), "due_date": JSON(task.dueDate), "priority": JSON(task.priority), "assignee_id": JSON(task.assigneeId)]
        if input.contains(where: { fields[$0.key] != $0.value }) { update(task, input) }
        guard sorted else { return }
        var ids = column.map(\.id).filter { $0 != id }
        ids.insert(id, at: other.flatMap { ids.firstIndex(of: $0) } ?? ids.count)
        if ids != column.map(\.id) { reorder(ids, moved: id) }
    }
}
