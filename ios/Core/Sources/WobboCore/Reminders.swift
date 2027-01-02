// What is due, and what others did that is about the user. What is due is planned on the device
// itself, so that it also works without a connection. See `web/src/lib/due.ts` and `notices.ts`.

import Foundation

/** Something to tell at a moment. */
public struct Reminder: Equatable, Sendable {
    public let id: String
    public let at: Date
    public let title: String
    public let body: String
    /** Without one, it's about the day. */
    public var taskId: String?
    /** What the task was due at, as a repeating one moves on. */
    public var due: String?

    public init(id: String, at: Date, title: String, body: String, taskId: String? = nil, due: String? = nil) {
        (self.id, self.at, self.title, self.body, self.taskId, self.due) = (id, at, title, body, taskId, due)
    }
}

/** The system doesn't keep more than 64 for an app, and those that someone asked for again have to fit too. */
public let mostReminders = 56
private let overviewDays = 7

extension Task {
    /** When it's due, to recognize whether that was told. */
    public var dueAt: String? { dueDate.flatMap { date in dueTime.map { "\(date)T\($0)" } } }
    /** Which time it is of one that repeats. */
    public var occurrence: String? { dueAt ?? dueDate }
}

/** A day before is at the same time, also when the clocks change. */
func reminderAt(_ date: String, _ time: String, minutesBefore: Int = 0, zone: TimeZone = .current) -> Date? {
    let clock = time.split(separator: ":").compactMap { Int($0) }
    guard let day = Day(date)?.adding(days: -(minutesBefore / 1440)), clock.count == 2 else { return nil }
    return gregorian(zone).date(from: DateComponents(year: day.year, month: day.month, day: day.day, hour: clock[0], minute: clock[1]))?.addingTimeInterval(Double(-(minutesBefore % 1440) * 60))
}

/** The next ones, the first first. Leaves out the ones with an ID that was `told` already. */
@MainActor public func reminders(_ state: Overview, after now: Date, told: Set<String> = [], zone: TimeZone = .current) -> [Reminder] {
    let settings = state.settings
    var all: [Reminder] = []
    func isMine(_ task: Task) -> Bool { task.assigneeId == nil || task.assigneeId == state.me }
    /** Those that can be done on a day, as some wait until then. */
    var views: [String: Overview] = [state.today: state]
    func view(_ day: String) -> Overview {
        if let view = views[day] { return view }
        let view = Overview(state.data, today: day)
        views[day] = view
        return view
    }

    if settings.notifyDue {
        for task in state.open where isMine(task) {
            guard let date = task.dueDate, let time = task.dueTime, let due = task.dueAt else { continue }
            let id = "due \(task.id) \(due)"
            if told.contains(id) { continue }
            // At the time itself when it was planned too late for the one before.
            guard let at = [settings.notifyBefore, 0].lazy.compactMap({ reminderAt(date, time, minutesBefore: $0, zone: zone) }).first(where: { $0 > now }) else { continue }
            if state.isWaiting(task), view(max(date, state.today)).isWaiting(task) { continue }
            let day = localDate(at, zone: zone)
            let when = date == day ? "" : "\(formatDate(date, today: day)) at "
            all.append(Reminder(id: id, at: at, title: task.name, body: when + formatTime(time, hour12: state.hour12), taskId: task.id, due: due))
        }
    }
    if settings.notifyOverview {
        // What is done meanwhile on another device isn't known, so not too far ahead.
        for offset in 0..<overviewDays {
            let day = addDays(localDate(now, zone: zone), offset), id = "day \(day)"
            guard !told.contains(id), let at = reminderAt(day, settings.notifyOverviewAt, zone: zone), at > now else { continue }
            let mine = view(day).available.filter { isMine($0) && $0.dueDate != nil && !$0.isFlexible }
            let due = mine.filter { $0.dueDate == day }.sorted(by: byDate), overdue = mine.count { $0.dueDate! < day }
            if due.isEmpty, overdue == 0 { continue }
            let title = [due.isEmpty ? nil : "\(due.count) \(due.count == 1 ? "task" : "tasks") today", overdue == 0 ? nil : "\(overdue) overdue"].compactMap { $0 }.joined(separator: ", ")
            all.append(Reminder(id: id, at: at, title: title, body: due.prefix(5).map(\.name).joined(separator: "\n") + (due.count > 5 ? "\nand \(due.count - 5) more" : "")))
        }
    }
    return Array(all.sorted { ($0.at, $0.id) < ($1.at, $1.id) }.prefix(mostReminders))
}

// What others did.

public struct Notice: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let kind: String
    public var taskId: String?
    public var projectId: String
    /** The name of the task or project. */
    public var name: String
    public var actorId: String?
    public var actor: String?
    /** The start of a comment. */
    public var body: String
    /** When something is due, for notices about that. */
    var due: String?
    public var at: Int64
    public var readAt: Int64?

    init(id: String, kind: String, taskId: String? = nil, projectId: String, name: String, actor: String? = nil, body: String, readAt: Int64? = nil) {
        (self.id, self.kind, self.taskId, self.projectId, self.name, self.actor, self.body, self.readAt) = (id, kind, taskId, projectId, name, actor, body, readAt)
        at = 0
    }

    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        kind = try fields.value(.kind, or: "")
        taskId = try fields.decodeIfPresent(String.self, forKey: .taskId)
        projectId = try fields.value(.projectId, or: "")
        name = try fields.value(.name, or: "")
        actorId = try fields.decodeIfPresent(String.self, forKey: .actorId)
        actor = try fields.decodeIfPresent(String.self, forKey: .actor)
        body = try fields.value(.body, or: "")
        due = try fields.decodeIfPresent(String.self, forKey: .due)
        at = try fields.value(.at, or: 0)
        readAt = try fields.decodeIfPresent(Int64.self, forKey: .readAt)
    }

    enum CodingKeys: String, CodingKey { case id, kind, name, actor, body, due, at, actorId = "actor_id", taskId = "task_id", projectId = "project_id", readAt = "read_at" }

    /** Something stopped working, which can't be turned off. */
    public var isProblem: Bool { ["sync", "sync_off", "problem"].contains(kind) }
    fileprivate func isWanted(_ settings: Settings) -> Bool {
        if isProblem { return true }
        return kind == "comment" ? settings.notifyComments : kind != "due" && settings.notifyAssigned
    }

    public var title: String {
        switch kind {
        case "sync": "Syncing needs your attention"
        case "sync_off": "Syncing is turned off"
        case "problem": String(body.prefix { $0 != "\n" })
        default: name
        }
    }

    public var text: String {
        let who = actor.flatMap { $0.isEmpty ? nil : $0 } ?? "Someone"
        switch kind {
        case "assigned": return "\(who) assigned this to you"
        case "turn": return "It’s your turn"
        case "comment": return "\(who): \(plainOf(body))"
        case "joined": return "\(who) joined this project"
        case "added": return "\(who) added you to this project"
        case "owner": return "\(who) made you the owner of this project"
        case "same": return "\(who) has this project too. Share it with them, so you both use the same one"
        case "problem": return body.firstIndex(of: "\n").map { String(body[body.index(after: $0)...]) } ?? ""
        case "sync", "sync_off": return body
        default: return "Due"
        }
    }
}

extension Overview {
    /** With when it was due. */
    public func describe(_ notice: Notice) -> String {
        guard notice.kind == "due", let parts = notice.due?.split(separator: "T").map(String.init), parts.count > 1 else { return notice.text }
        return "Due \(parts[0] == today ? "" : "\(inText(parts[0], today: today)) ")at \(formatTime(parts[1], hour12: hour12))"
    }
}

/** Those to tell about, the latest first. Their IDs start with the time. */
func newNotices(_ items: [Notice], since seen: String, _ settings: Settings) -> [Notice] {
    Array(items.filter { $0.id > seen && $0.readAt == nil && $0.isWanted(settings) }.prefix(5))
}

extension Space {
    /** What others did since `seen`, the first first, and until where that is. The first time only finds out where to start. */
    public func newNotices(since seen: String?) async -> (notices: [Notice], seen: String)? {
        // Nothing to ask for most of the time.
        if let seen, state.data.unread.isEmpty { return ([], seen) }
        guard let page: FeedPage<Notice> = try? await api.get("/notices") else { return nil }
        let latest = page.items.first?.id ?? seen ?? ""
        return (seen.map { WobboCore.newNotices(page.items, since: $0, state.settings).reversed() } ?? [], latest)
    }

    /** The server sends emails and such at the time that it is here. */
    public func shareTimezone(_ zone: String = TimeZone.current.identifier) {
        if state.user != nil, zone.contains("/"), zone != state.settings.timezone { updateSettings(["timezone": .string(zone)]) }
    }
}
