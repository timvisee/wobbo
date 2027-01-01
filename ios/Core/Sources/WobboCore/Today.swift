// What there is to do today, and tasks that repeat roughly every so often. See `web/src/lib/chores.ts`.

import Foundation

public enum Phase: Sendable { case early, good, late }

/** How well a day suits a flexible task. The level goes up to 1, when it's as late as it should get. */
public func ripeness(_ task: Task, today: String) -> (phase: Phase, level: Double)? {
    guard task.isFlexible, let rule = task.recurrence, let due = task.dueDate else { return nil }
    let parts = ruleParts(rule)
    let days = (["DAILY": 1, "WEEKLY": 7, "MONTHLY": 30, "YEARLY": 365][parts["FREQ"] ?? ""] ?? 1) * (parts["INTERVAL"].flatMap { Int($0) } ?? 1)
    let slack = max(1, Int((Double(days) / 4).rounded()))
    let past = daysBetween(due, today)
    // Never on the day it was done, for what comes back every day.
    let phase: Phase = past < -min(slack, days - 1) ? .early : past <= slack ? .good : .late
    return (phase, min(1, max(0, Double(days + past) / Double(days + slack))))
}

/** Whether a task had to be done before today. Flexible ones never do. */
public func isOverdue(_ task: Task, today: String) -> Bool { !task.isFlexible && task.dueDate.map { $0 < today } == true }
public func isGoodTime(_ task: Task, today: String) -> Bool { ripeness(task, today: today).map { $0.phase != .early } ?? false }

/** Whose turn it is after the current one. Skips who can't sign in, they keep their place. */
public func nextTurn(_ task: Task, members: [Member]) -> Member? {
    let people = task.turns.compactMap { id in members.first { $0.id == id } }
    guard task.recurrence != nil, people.count > 1 else { return nil }
    let from = (people.firstIndex { $0.id == task.assigneeId } ?? -1) + 1
    return (people[from...] + people[..<from]).first { !$0.disabled }
}

/**
 * Put the tasks of a day in the chosen order, with new ones at the end. Those
 * with a time always follow the clock, in the places that such tasks have.
 */
func arrange(_ tasks: [Task], ids: [String]) -> [Task] {
    let places = Dictionary(ids.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
    // Sorting keeps the order of what is equal.
    let ordered = tasks.enumerated().sorted { (places[$0.element.id] ?? ids.count, $0.offset) < (places[$1.element.id] ?? ids.count, $1.offset) }.map(\.element)
    var timed = ordered.filter { $0.dueTime != nil }.sorted { $0.dueTime! < $1.dueTime! }[...]
    return ordered.map { $0.dueTime == nil ? $0 : timed.removeFirst() }
}

/** The tasks on the Today page. */
@MainActor public struct TodayLists {
    public let overdue: [Task]
    public let now: [Task]
    /** Flexible ones that can be done today, the ones that had to wait longest first. */
    public let good: [Task]
    /** How many are left out as they wait for something. */
    public let waiting: Int

    public var isEmpty: Bool { overdue.isEmpty && now.isEmpty && good.isEmpty }

    public init(_ state: Overview) {
        let today = state.today, view = state.options(.today)
        let all = state.forPage(.today, state.open).filter { task in task.dueDate.map { $0 <= today } == true || isGoodTime(task, today: today) }
        let shown = view.waiting ? all : all.filter { !state.isWaiting($0) }
        waiting = all.count - shown.count
        overdue = shown.filter { isOverdue($0, today: today) }.sorted(by: view.sort.isBefore)
        let ids = state.settings.planned(on: today)
        let chosen = Set(ids ?? [])
        let due = shown.filter { $0.isFlexible ? chosen.contains($0.id) && isGoodTime($0, today: today) : $0.dueDate == today }.sorted(by: byDate)
        // By date is the usual way, which includes the order that was planned.
        now = view.sort == .date ? (ids.map { arrange(due, ids: $0) } ?? due) : due.sorted(by: view.sort.isBefore)
        let picked = Set(now.map(\.id))
        good = shown.filter { isGoodTime($0, today: today) && !picked.contains($0.id) }.sorted { a, b in
            let first = ripeness(a, today: today)!.level, second = ripeness(b, today: today)!.level
            return first == second ? byDate(a, b) : first > second
        }
    }
}
