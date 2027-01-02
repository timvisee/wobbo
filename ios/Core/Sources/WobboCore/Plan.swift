// Planning a day: which tasks to go through, how much fits, and in what order.
// See `web/src/lib/plan.ts`.

import Foundation
import Observation

public enum Reason: Int, Sendable {
    case overdue, today, good, soon, important
    public var isSuggestion: Bool { rawValue >= Reason.good.rawValue }
}

public struct ToPlan: Equatable, Sendable {
    public let task: Task
    public let reason: Reason
}

/** How many tasks to suggest, besides those that are due. */
private let suggestionCount = 5
private let soonDays = 3
/** As many as fit with the other settings. More than that is hardly a plan. */
private let maxOrdered = 50

/** The open tasks to go through, in order. */
func toPlan(_ tasks: [Task], today: String, me: String, owned: Set<String>) -> [ToPlan] {
    let until = addDays(today, soonDays)
    func reason(_ task: Task) -> Reason? {
        if task.isFlexible { return isGoodTime(task, today: today) ? .good : nil }
        guard let due = task.dueDate else { return task.priority <= 2 ? .important : nil }
        if due <= today { return due < today ? .overdue : .today }
        // What repeats comes back by itself, no need to get ahead with it.
        return due <= until && task.recurrence == nil ? .soon : nil
    }
    let all = tasks.filter { $0.assigneeId == nil ? owned.contains($0.projectId) : $0.assigneeId == me }.compactMap { task in reason(task).map { ToPlan(task: task, reason: $0) } }
    func key(_ item: ToPlan) -> (Int, String, Int, Double) { (item.reason.rawValue, "\(item.task.dueDate ?? "null") \(item.task.dueTime ?? "99")", item.task.priority, item.task.position) }
    return all.sorted { key($0) < key($1) }
}

/** Whether there is enough to plan to bring it up. */
func worthPlanning(_ items: [ToPlan]) -> Bool { items.contains { $0.reason == .overdue } || items.count { $0.reason == .today } >= 3 }

private func median(_ numbers: [Int]) -> Int {
    let sorted = numbers.sorted(), half = sorted.count / 2
    return sorted.count % 2 == 1 ? sorted[half] : (sorted[half - 1] + sorted[half] + 1) / 2
}

public struct Pace: Equatable, Sendable {
    public let count: Int
    /** Such as “on a Friday”. */
    public let period: String
}

/** What someone usually completes on a day like today, given the days of all they completed. */
public func usualPace(_ completed: [String], today: String) -> Pace? {
    let counts = completed.filter { $0 != today }.reduce(into: [:]) { $0[$1, default: 0] += 1 }
    guard let first = counts.keys.min(), first <= addDays(today, -14) else { return nil }
    let same = (1...8).map { addDays(today, -7 * $0) }.filter { $0 >= first }
    let usual = same.count >= 4 ? median(same.map { counts[$0] ?? 0 }) : 0
    if usual > 0 { return Pace(count: usual, period: "on a \(dayNames[weekday(today)])") }
    let active = (1...28).compactMap { counts[addDays(today, -$0)] }
    return active.count >= 5 ? Pace(count: median(active), period: "a day") : nil
}

/** How full the day is, in words. This is a hint, so it stays friendly. */
public func describeDay(planned: Int, done: Int, pace: Pace?) -> (text: String, over: Bool) {
    let parts = [done > 0 ? "\(done) done" : nil, planned > 0 ? "\(planned) planned" : nil].compactMap { $0 }
    let amount = parts.isEmpty ? "Nothing planned yet" : parts.joined(separator: ", ")
    guard let pace else { return (amount, false) }
    if planned + done <= pace.count { return ("\(amount). You usually finish about \(pace.count) \(pace.period).", false) }
    if planned == 0 { return ("\(amount), more than usual.", false) }
    return ("\(amount), and you usually finish about \(pace.count) \(pace.period). Maybe something can wait.", true)
}

private func agoInDays(_ date: String, today: String) -> String {
    let days = daysBetween(date, today)
    func about(_ each: Double) -> Int { Int((Double(days) / each).rounded()) }
    return days <= 0 ? "today" : days == 1 ? "yesterday" : days < 21 ? "\(days) days ago" : days < 60 ? "\(about(7)) weeks ago" : days < 700 ? "\(about(30.4)) months ago" : "\(about(365)) years ago"
}

/** Such as “Good time, last done 8 days ago”. */
public func describeRipeness(_ task: Task, today: String, short: Bool = false) -> String {
    let last = task.lastDoneAt.map { "last done \(agoInDays(localDate(ms: $0), today: today))" } ?? "not done yet"
    switch ripeness(task, today: today)?.phase {
    case .good where !short: return "Good time, \(last)"
    case .late: return "Been a while, \(last)"
    default: return last.prefix(1).uppercased() + last.dropFirst()
    }
}

extension Overview {
    public var plannedOrder: [String]? { settings.planned(on: today) }
    public var toPlan: [ToPlan] { WobboCore.toPlan(available, today: today, me: me, owned: Set(data.projects.filter { $0.ownerId == me }.map(\.id))) }
    /** Whether to bring up planning on the page of today. */
    public var suggestsPlanning: Bool { settings.uses(.plan) && settings.planHint && plannedOrder == nil && settings.planLater != today && worthPlanning(toPlan) }

    /** What is due today, in the chosen order if there is one. Flexible tasks only when they were chosen. */
    func todaysTasks(_ tasks: [Task], chosen: Set<String> = []) -> [Task] {
        let ids = plannedOrder, picked = chosen.union(ids ?? [])
        let due = tasks.filter { $0.isFlexible ? picked.contains($0.id) && isGoodTime($0, today: today) : $0.dueDate == today }.sorted(by: byDate)
        return ids.map { arrange(due, ids: $0) } ?? due
    }
}

/** This visit. The choices themselves are saved right away, in the tasks. */
@MainActor @Observable public final class Planning {
    private struct Decision {
        /** What it was before, to go back. */
        let before: Task
        let reason: Reason
        let today: Bool
        let undo: (() -> Void)?
        var id: String { before.id }
    }
    public struct Progress {
        public let current: ToPlan?
        public let number: Int
        public let total: Int
        public let canGoBack: Bool
    }

    @ObservationIgnored private unowned let space: Space
    private var date = ""
    private var decisions: [Decision] = []
    private var finished = false
    private var state: Overview { space.state }

    init(_ space: Space) { self.space = space }

    /** Start, or continue when that was today. */
    public func open() {
        guard date != state.today else { return }
        (date, decisions, finished) = (state.today, [], state.plannedOrder != nil)
    }

    /** Completing it was undone in the message about it. */
    private func isTakenBack(_ decision: Decision) -> Bool {
        decision.undo != nil && state.task(decision.id).map { !$0.isDone && $0.dueDate == decision.before.dueDate } == true
    }

    public var progress: Progress {
        let made = decisions.filter { !isTakenBack($0) }, decided = Set(made.map(\.id))
        let left = state.toPlan.filter { !decided.contains($0.task.id) }
        let suggestions = left.filter(\.reason.isSuggestion).prefix(max(0, suggestionCount - made.count(where: \.reason.isSuggestion)))
        let todo = finished ? [] : left.filter { !$0.reason.isSuggestion } + suggestions
        return Progress(current: todo.first, number: made.count + 1, total: made.count + todo.count, canGoBack: !made.isEmpty)
    }

    /** What is for today, without what others are going to do. */
    public var myDay: [Task] { state.todaysTasks(state.available, chosen: Set(decisions.filter(\.today).map(\.id))).filter { $0.assigneeId == nil || $0.assigneeId == state.me } }

    /** How many tasks were chosen for today so far, or all of them in the end. */
    public var chosen: Int {
        let undecided = finished ? [] : Set(state.toPlan.map(\.task.id)).subtracting(decisions.map(\.id))
        return myDay.count { !undecided.contains($0.id) }
    }

    private func decide(_ item: ToPlan, today: Bool = false, undo: (() -> Void)? = nil) {
        decisions.removeAll { $0.id == item.task.id }
        decisions.append(Decision(before: item.task, reason: item.reason, today: today, undo: undo))
    }

    /**
     * Finish once every task had its turn. Not while the latest tasks are still on their
     * way, as what this device remembers may not be all of it.
     */
    public func finishWhenDone() {
        let latest = space.connection.loaded || !space.connection.online
        if latest, !finished, !decisions.isEmpty, progress.current == nil { finish() }
    }

    /** Change the date of a task, or keep what it has. */
    public func choose(_ item: ToPlan, _ input: Fields = [:]) {
        let task = item.task, today = input["due_date"]?.text == state.today
        decide(item, today: today)
        // Now is as good a time as its date, which tells how long it has been.
        let now = dates(task)
        let changes = input.filter { key, value in value != now[key] && !(today && task.isFlexible && key == "due_date") }
        if !changes.isEmpty { space.update(task, changes) }
    }
    private func dates(_ task: Task) -> Fields { ["due_date": JSON(task.dueDate), "due_time": JSON(task.dueTime), "recurrence": JSON(task.recurrence), "wait_until": JSON(task.waitUntil)] }

    /** When it comes back after leaving out this time. */
    public func skips(_ task: Task) -> String? { task.recurrence.flatMap { rule in task.dueDate.flatMap { nextOccurrence(rule: rule, due: $0, today: state.today) } } }

    /** Not this time: leave out this occurrence, or take off the date. */
    public func letGo(_ item: ToPlan) {
        let task = item.task
        guard let next = skips(task), let rule = task.recurrence, let due = task.dueDate else { return choose(item, ["due_date": nil, "due_time": nil, "recurrence": nil]) }
        // The rest moves along just like when it's completed.
        choose(item, ["due_date": .string(next), "recurrence": .string(ruleAfter(rule, due: due, next: next)), "wait_until": JSON(movedAlong(task.waitUntil, from: due, to: next))])
    }

    public func complete(_ item: ToPlan) { decide(item, undo: space.complete(item.task)) }

    public func goBack() {
        finished = false
        guard let index = decisions.lastIndex(where: { !isTakenBack($0) }) else { return decisions = [] }
        let last = decisions[index]
        decisions.removeSubrange(index...)
        if let undo = last.undo { return undo() }
        guard let task = state.task(last.id), dates(task) != dates(last.before) else { return }
        space.update(task, dates(last.before))
    }

    public func finish() {
        finished = true
        space.saveOrder(myDay.map(\.id))
    }
    public func again() { (decisions, finished) = ([], false) }
}

extension Space {
    /** The order for today. */
    public func saveOrder(_ ids: [String]) { updateSettings(["planned": ["date": .string(state.today), "ids": JSON(Array(ids.prefix(maxOrdered)))]]) }
}
