// The log of what happened to tasks, see `web/src/lib/activity.ts`.

import Foundation

public struct Entry: Codable, Sendable, Identifiable, Equatable {
    public struct Actor: Codable, Sendable, Equatable {
        public var id: String?
        public var name: String
    }
    public let id: String
    public var projectId: String
    public var taskId: String?
    public var user: Actor?
    public var at: Int64
    var kind: String
    public var content: String
    var changes: Fields
    /** Whether the task is `open`, in the `trash`, or `gone`. */
    public var task: String

    enum CodingKeys: String, CodingKey { case id, user, at, kind, content, changes, task, projectId = "project_id", taskId = "task_id" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        projectId = try fields.value(.projectId, or: "")
        taskId = try fields.decodeIfPresent(String.self, forKey: .taskId)
        user = try fields.decodeIfPresent(Actor.self, forKey: .user)
        at = try fields.value(.at, or: 0)
        kind = try fields.value(.kind, or: "")
        content = try fields.value(.content, or: "")
        changes = try fields.value(.changes, or: [:])
        task = try fields.value(.task, or: "open")
    }
}

/** A part of a long list, as the server sends it. */
public struct FeedPage<Item: Codable & Sendable>: Codable, Sendable {
    public var items: [Item]
    public var nextCursor: String?
    enum CodingKeys: String, CodingKey { case items, nextCursor = "next_cursor" }
}
extension FeedPage where Item: Identifiable {
    /** Put the latest page before what was loaded already. */
    public func following(_ latest: FeedPage) -> FeedPage {
        // Without overlap there would be a gap.
        guard let last = latest.items.last, latest.nextCursor != nil, let index = items.firstIndex(where: { $0.id == last.id }), index + 1 < items.count else { return latest }
        return FeedPage(items: latest.items + items[(index + 1)...], nextCursor: nextCursor)
    }
    /** With the next page after it. */
    public func followed(by next: FeedPage) -> FeedPage {
        let known = Set(items.map(\.id))
        return FeedPage(items: items + next.items.filter { !known.contains($0.id) }, nextCursor: next.nextCursor)
    }
}

private func listing(_ parts: [String]) -> String { parts.count < 2 ? parts.joined() : "\(parts.dropLast().joined(separator: ", ")) and \(parts.last!)" }

/** What something was, and what it became. */
private func change(_ changes: Fields, _ name: String) -> (from: JSON, to: JSON)? { changes[name]?.fields.map { ($0["from"] ?? .null, $0["to"] ?? .null) } }
private func schedule(_ value: JSON) -> Schedule { Schedule(dueDate: value.fields?["due_date"]?.text, dueTime: value.fields?["due_time"]?.text, recurrence: value.fields?["recurrence"]?.text) }

extension Overview {
    private func when(_ schedule: Schedule) -> String {
        let text = describe(schedule)
        return ["Today", "Tomorrow", "Yesterday"].contains { text.hasPrefix($0) } ? text.prefix(1).lowercased() + text.dropFirst() : text
    }

    /** What someone did, such as “renamed it”. */
    private func changed(_ changes: Fields) -> [String] {
        var all: [String] = []
        if let (from, to) = change(changes, "content") { all.append("renamed it from “\(plainOf(from.text ?? ""))” to “\(plainOf(to.text ?? ""))”") }
        if let (old, new) = change(changes, "due") {
            let from = schedule(old), to = schedule(new)
            if from.dueDate != to.dueDate || from.dueTime != to.dueTime { all.append(to.dueDate == nil ? "removed its date" : "\(from.dueDate != nil ? "moved it to" : "scheduled it for") \(when(to))") }
            if from.recurrence != to.recurrence, to.recurrence != nil || to.dueDate != nil { all.append(to.recurrence.map { "made it repeat \(describeRule($0))" } ?? "stopped it from repeating") }
        }
        if let (_, to) = change(changes, "priority") {
            let level = to.number ?? 4
            all.append(level == 4 ? "removed its priority" : "set its priority to \((priorityNames.indices.contains(level) ? priorityNames[level] : "none").lowercased())")
        }
        if let (_, to) = change(changes, "assignee") { all.append(to.fields.map { "assigned it to \($0["id"]?.text == me ? "you" : $0["name"]?.text ?? "someone")" } ?? "unassigned it") }
        if let (from, to) = change(changes, "labels") {
            let before = from.items?.compactMap(\.text) ?? [], after = to.items?.compactMap(\.text) ?? []
            let added = after.filter { !before.contains($0) }, removed = before.filter { !after.contains($0) }
            if !added.isEmpty { all.append("added \(added.map { "@\($0)" }.joined(separator: " "))") }
            if !removed.isEmpty { all.append("removed \(removed.map { "@\($0)" }.joined(separator: " "))") }
        }
        /** These have names. They are empty if it's gone already. */
        func named(_ name: String, _ none: String, _ some: (String) -> String, _ other: String) {
            guard let (_, to) = change(changes, name) else { return }
            all.append(to == .null ? none : to.text.flatMap { $0.isEmpty ? nil : some($0) } ?? other)
        }
        named("section", "moved it out of its section", { "moved it to the section “\($0)”" }, "moved it to another section")
        named("parent", "made it a task of its own", { "made it part of “\($0)”" }, "made it part of another task")
        if let (_, to) = change(changes, "wait_until") { all.append(to.text.map { "hid it until \(when(Schedule(dueDate: $0)))" } ?? "stopped hiding it until a date") }
        named("waits_for", "made it no longer wait for another task", { "made it wait for “\($0)”" }, "made it wait for another task")
        if changes["description"]?.flag == true { all.append("changed its description") }
        if changes["turns"]?.flag == true { all.append("changed who takes turns") }
        return all
    }

    /** What happened, to go after the name of who did it. */
    public func describe(_ entry: Entry) -> String {
        let other = project(entry.changes["project_id"]?.text)?.name ?? "another project"
        switch entry.kind {
        case "added": return "added it"
        case "deleted": return "deleted it"
        case "restored": return "took it out of the trash"
        case "reopened": return "reopened it"
        case "commented": return "commented on it"
        case "moved_here": return "moved it here from \(other)"
        case "moved_away": return "moved it to \(other)"
        case "summary": return "\(entry.changes["what"]?.text ?? "changed") \(plural(entry.changes["count"]?.number ?? 0, "task"))"
        case "completed":
            let due = change(entry.changes, "due").map { schedule($0.to) }.flatMap { $0.dueDate == nil ? nil : when($0) }
            let turn = change(entry.changes, "assignee")?.to.fields.map { $0["id"]?.text == me ? "your turn" : "\($0["name"]?.text ?? "someone")’s turn" }
            let next = [due, turn].compactMap { $0 }.joined(separator: ", ")
            if next.isEmpty { return "completed it" }
            return "completed it, next \(due?.first.map { $0.isNumber || $0.isUppercase } == true ? "on " : "")\(next)"
        default:
            let text = listing(changed(entry.changes))
            return text.isEmpty ? "changed it" : text
        }
    }

    public func who(_ entry: Entry) -> String { entry.user.map { $0.id != nil && $0.id == me ? "You" : $0.name } ?? "Someone" }

    /** Only gave it another day, as happens to a lot of tasks when plans change. */
    private func isMoved(_ entry: Entry) -> Bool {
        guard entry.kind == "changed", Array(entry.changes.keys) == ["due"], let (old, new) = change(entry.changes, "due") else { return false }
        let from = schedule(old), to = schedule(new)
        return from.dueDate != nil && to.dueDate != nil && from.dueDate != to.dueDate && from.recurrence == to.recurrence
    }

    /** What someone did many times in a row goes together, such as adding a whole list. */
    public func grouped(_ entries: [Entry], most: Int = 3) -> [EntryGroup] {
        var groups: [(key: String, text: String, entries: [Entry])] = []
        /** Only sentences that can be about several tasks, such as “moved it to Friday”. */
        func canJoin(_ text: String) -> Bool { text.range(of: #"^\w+ it\b"#, options: .regularExpression) != nil && text.range(of: #"\bit.*\bits?\b"#, options: .regularExpression) == nil }
        for entry in entries {
            // When it comes back, or the day it moved to, can differ.
            let same = entry.kind == "completed" ? "completed it" : isMoved(entry) ? "moved it to another day" : describe(entry)
            let key = "\(entry.user?.id ?? entry.user?.name ?? "") \(entry.projectId) \(same)"
            if let last = groups.last, last.key == key, entry.taskId != nil, canJoin(same), last.entries.last!.at - entry.at < 3_600_000 { groups[groups.count - 1].entries.append(entry) }
            else { groups.append((key, same, [entry])) }
        }
        return groups.flatMap { group in
            let all = group.entries
            if all.count <= most { return all.map { EntryGroup(id: $0.id, text: describe($0), entries: [$0]) } }
            let first = describe(all[0]), base = isMoved(all[0]) && all.allSatisfy { describe($0) == first } ? first : group.text
            // The same task may be in there more than once.
            let count = Set(all.map(\.taskId)).count, place = base.range(of: #"\bit\b"#, options: .regularExpression)
            return [EntryGroup(id: all[0].id, text: place.map { base.replacingCharacters(in: $0, with: count == 1 ? "a task" : "\(count) tasks") } ?? base, entries: all)]
        }
    }
}

/** The same thing that someone did to several tasks after each other. */
public struct EntryGroup: Identifiable, Sendable {
    public let id: String
    public let text: String
    public let entries: [Entry]
}

/** How long ago, as a date after a day or two. */
public func ago(_ at: Int64, now: Int64, today: String) -> String {
    let minutes = Int((now - at) / 60_000), date = localDate(ms: at)
    if minutes < 1 { return "just now" }
    if minutes < 60 { return "\(plural(minutes, "minute")) ago" }
    return date == today ? "\(plural(minutes / 60, "hour")) ago" : inText(date, today: today)
}

/** A day before today, or around it. */
public func formatPastDay(_ date: String, today: String) -> String { abs(daysBetween(date, today)) < 2 ? formatDate(date, today: today) : formatLongDate(date) + (date.prefix(4) == today.prefix(4) ? "" : " \(date.prefix(4))") }

/** A deleted task, followed by its subtasks. */
public struct Trashed: Codable, Sendable, Identifiable {
    public let id: String
    public let deletedAt: Int64
    public let tasks: [Task]
    enum CodingKeys: String, CodingKey { case id, tasks, deletedAt = "deleted_at" }
}

// The list of notices.

/** Of the same kind, when someone assigns a whole list at once. */
public struct NoticeGroup: Identifiable, Sendable {
    public let first: Notice
    public let ids: [String]
    public let isUnread: Bool
    public var id: String { first.id }
}

public func groupNotices(_ items: [Notice], isRead: (Notice) -> Bool) -> [NoticeGroup] {
    var groups: [[Notice]] = []
    for item in items {
        if let last = groups.last?.last, item.kind == "assigned", last.kind == "assigned", last.actorId == item.actorId, last.actor == item.actor, last.at - item.at < 600_000, isRead(last) == isRead(item) { groups[groups.count - 1].append(item) }
        else { groups.append([item]) }
    }
    return groups.flatMap { $0.count < 4 ? $0.map { [$0] } : [$0] }.map { NoticeGroup(first: $0[0], ids: $0.map(\.id), isUnread: !isRead($0[0])) }
}

extension Space {
    /** More of a list that comes in parts. */
    public func more<Item: Codable & Sendable>(_ path: String, after cursor: String) async -> FeedPage<Item>? {
        await load("\(path)\(path.contains("?") ? "&" : "?")cursor=\(cursor.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? cursor)", keep: false)
    }

    public func read(_ notices: [Notice]) {
        if notices.isEmpty { return }
        // The server takes this many at once.
        change("POST", "/notices/read", ["ids": JSON(notices.prefix(200).map(\.id))]) { data in
            var data = data
            for subject in notices.map({ $0.taskId ?? $0.projectId }) { if let index = data.unread.firstIndex(of: subject) { data.unread.remove(at: index) } }
            return data
        }
    }

    /** Whoever opens a task knows about it. */
    public func readNotices(of task: String) {
        guard state.data.unread.contains(task) else { return }
        change("POST", "/notices/read", ["task_id": .string(task)]) { data in
            var data = data
            data.unread.removeAll { $0 == task }
            return data
        }
    }

    public func readAll(upTo latest: Notice) {
        change("POST", "/notices/read", ["until": .string(latest.id)]) { data in
            var data = data
            data.unread = []
            return data
        }
    }

    public func updateComment(_ task: Task, _ id: String, _ content: String) {
        change("PATCH", "/comments/\(id)", ["content": .string(content)], name: content) { $0.changingComments(task.id, by: 0) { all in for i in all.indices where all[i].id == id { all[i].content = content } } }
    }
}
