// How to show tasks on a page: in which order and in which groups. See `web/src/lib/views.ts`.

import Foundation

public enum Sort: String, Sendable, CaseIterable {
    case manual, date, priority, name, added, wait
    public var title: String {
        switch self {
        case .manual: "Manual"
        case .date: "Date"
        case .priority: "Priority"
        case .name: "Name"
        case .added: "Newest first"
        case .wait: "Back first"
        }
    }
}

public enum GroupBy: String, Sendable, CaseIterable {
    case section, none, date, priority, person, label, project
    public var title: String { self == .none ? "Nothing" : rawValue.capitalized }
}

public struct ViewOptions: Sendable, Equatable {
    public var sort: Sort
    public var group: GroupBy
    public var waiting = false
    public var completed = false
    public var others = true

    var fields: Fields { ["sort": .string(sort.rawValue), "group": .string(group.rawValue), "waiting": .bool(waiting), "completed": .bool(completed), "others": .bool(others)] }
}

private let sorts: [Sort] = [.date, .priority, .name, .added]
private let groups: [GroupBy] = [.none, .date, .priority, .project, .label]

/** The raw value is what it's called in the settings. */
public enum Page: String, Sendable {
    case project, today, upcoming, assigned, waiting, label

    public var sorts: [Sort] {
        switch self {
        case .project: [.manual] + WobboCore.sorts
        case .waiting: [.wait] + WobboCore.sorts
        default: WobboCore.sorts
        }
    }
    public var groups: [GroupBy] {
        switch self {
        case .project: [.section, .none, .date, .priority, .person, .label]
        case .today: [.date, .none, .priority, .project, .label]
        case .upcoming: []
        case .label: WobboCore.groups.filter { $0 != .label }
        default: WobboCore.groups
        }
    }
    /** Without changes by the user. */
    public var usual: ViewOptions {
        switch self {
        case .project: ViewOptions(sort: .manual, group: .section)
        case .today, .upcoming: ViewOptions(sort: .date, group: .date, others: false)
        case .assigned, .label: ViewOptions(sort: .date, group: .none)
        case .waiting: ViewOptions(sort: .wait, group: .none, waiting: true)
        }
    }

    /** Fill in what the user didn't change. Skips options that don't exist here, or not anymore. */
    func complete(_ changes: Fields?) -> ViewOptions {
        var view = usual
        if let sort = sorts.first(where: { $0.rawValue == changes?["sort"]?.text }) { view.sort = sort }
        if let group = groups.first(where: { $0.rawValue == changes?["group"]?.text }) { view.group = group }
        view.waiting = changes?["waiting"]?.flag ?? view.waiting
        view.completed = changes?["completed"]?.flag ?? view.completed
        view.others = changes?["others"]?.flag ?? view.others
        return view
    }

    /** What differs from the default, which is all that is stored. */
    func changes(_ view: ViewOptions) -> Fields {
        let usual = usual.fields
        return view.fields.filter { usual[$0.key] != $0.value }
    }
}

public struct TaskGroup: Sendable, Identifiable {
    public let id: String
    public let title: String
    public let tasks: [Task]
    /** What tasks in this group have in common, to move one there. */
    public var input: Fields?
}

/** Split up tasks. Groups without any are left out, unless all that can be moved to are needed. */
func groupTasks(_ tasks: [Task], by: GroupBy, today: String, people: [Member], projects: [Project], all needed: Bool = false) -> [TaskGroup] {
    func group(_ id: String, _ title: String, _ input: Fields? = nil, _ includes: (Task) -> Bool) -> TaskGroup { TaskGroup(id: id, title: title, tasks: tasks.filter(includes), input: input) }
    var all: [TaskGroup]
    switch by {
    case .date:
        let tomorrow = addDays(today, 1), week = addDays(today, 7)
        all = [
            group("overdue", "Overdue") { isOverdue($0, today: today) },
            // Including flexible ones that could have been done before.
            group("today", "Today", ["due_date": .string(today)]) { task in task.dueDate.map { $0 <= today } == true && !isOverdue(task, today: today) },
            group("tomorrow", "Tomorrow", ["due_date": .string(tomorrow)]) { $0.dueDate == tomorrow },
            group("week", "Next 7 days") { $0.dueDate.map { $0 > tomorrow && $0 <= week } == true },
            group("later", "Later") { $0.dueDate.map { $0 > week } == true },
            group("none", "No date", ["due_date": nil]) { $0.dueDate == nil },
        ]
    case .priority: all = (1...4).map { priority in group("\(priority)", priority == 4 ? "No priority" : priorityNames[priority], ["priority": JSON(priority)]) { $0.priority == priority } }
    case .person: all = people.map { person in group(person.id, person.name, ["assignee_id": .string(person.id)]) { $0.assigneeId == person.id } } + [group("none", "Nobody", ["assignee_id": nil]) { $0.assigneeId == nil }]
    case .label:
        let names = Set(tasks.flatMap(\.labels)).sorted(by: isNaturallyBefore)
        all = names.map { name in group("@\(name)", "@\(name)") { $0.labels.contains(name) } } + [group("none", "No label") { $0.labels.isEmpty }]
    case .project: all = projects.map { project in group(project.id, project.name) { $0.projectId == project.id } }
    case .none, .section: return [TaskGroup(id: "all", title: "", tasks: tasks)]
    }
    all.removeAll { $0.tasks.isEmpty && !(needed && $0.input != nil) }
    return all
}

/** Such as “Step 2” before “Step 10”. */
func isNaturallyBefore(_ a: String, _ b: String) -> Bool { natural(a, b) == .orderedAscending }
private func natural(_ a: String, _ b: String) -> ComparisonResult { a.compare(b, options: [.numeric, .caseInsensitive, .diacriticInsensitive]) }

func byPosition(_ a: Task, _ b: Task) -> Bool { (a.position, a.createdAt) < (b.position, b.createdAt) }
/** By date and time, tasks without either go last. */
func byDate(_ a: Task, _ b: Task) -> Bool {
    let first = (a.dueDate ?? "9999", a.dueTime ?? "99", a.priority), second = (b.dueDate ?? "9999", b.dueTime ?? "99", b.priority)
    return first == second ? byPosition(a, b) : first < second
}

extension Sort {
    func isBefore(_ a: Task, _ b: Task) -> Bool {
        switch self {
        case .manual: return byPosition(a, b)
        case .date: return byDate(a, b)
        case .priority: return a.priority == b.priority ? byDate(a, b) : a.priority < b.priority
        case .name:
            let order = natural(a.name, b.name)
            return order == .orderedSame ? byPosition(a, b) : order == .orderedAscending
        case .added: return a.createdAt == b.createdAt ? byPosition(a, b) : a.createdAt > b.createdAt
        case .wait: return a.waitUntil == b.waitUntil ? byDate(a, b) : (a.waitUntil ?? "9") < (b.waitUntil ?? "9")
        }
    }
}

/**
 * An order from the screen, with the tasks that aren't on it put back after the one
 * they followed. Such as those that wait, which would end up last otherwise. Nothing
 * followed one that was just moved here.
 */
func withHidden(_ ids: [String], tasks: [Task], moved: String? = nil) -> [String] {
    let shown = Set(ids)
    let listed = tasks.filter { shown.contains($0.id) && $0.id != moved }
    guard let first = listed.first else { return ids }
    let sections = Set(listed.map(\.sectionId))
    let before = tasks.filter { $0.id != moved && $0.projectId == first.projectId && $0.parentId == first.parentId && sections.contains($0.sectionId) }.sorted(by: byPosition)
    var order = ids
    for (i, task) in before.enumerated() where !shown.contains(task.id) {
        order.insert(task.id, at: i > 0 ? order.firstIndex(of: before[i - 1].id)! + 1 : 0)
    }
    return order
}

/** Text to compare with, so that “cafe” finds “Café”. */
/** The words that someone searches for. */
public func wordsOf(_ query: String) -> [String] { fold(query).split(whereSeparator: \.isWhitespace).map(String.init) }

/** Whether every word is the start of one in the text. */
public func startsWords(_ text: String, _ words: [String]) -> Bool {
    let text = fold(text), plain = " \(text) " + String(text.map { $0.isLetter || $0.isNumber ? $0 : " " })
    return words.allSatisfy { plain.contains(" \($0)") }
}

public func fold(_ text: String) -> String { text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil).lowercased() }
