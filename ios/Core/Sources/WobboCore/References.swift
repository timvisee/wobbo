// Links to other tasks, see `web/src/lib/references.ts`. In text they are Markdown links to where
// the task opens, so that they also work in other apps. `&` in front of a name is the quick way to make one.

import Foundation

public func taskUrl(_ server: String, _ id: String) -> String { "\(server.hasSuffix("/") ? String(server.dropLast()) : server)/today?task=\(id)" }

/** A name can have marks that mean something in Markdown. */
public func linkTo(_ server: String, _ task: Task) -> String {
    let name = task.name.prefix(400).map { mark in mark == "[" ? "(" : mark == "]" ? ")" : "\\`*_~".contains(mark) ? "\\\(mark)" : String(mark) }.joined()
    return "[\(name)](\(taskUrl(server, task.id)))"
}

private let link = try! NSRegularExpression(pattern: #"(?<=^|\s)\[([^\[\]\n]{1,1000})\]\((https?://[^\s()<>]+)\)(?=[.,;:!?)]*(?:\s|$))"#)

private let taskLink = try! NSRegularExpression(pattern: #"(?<=/today\?task=)[\w-]+"#)

/** Let links to tasks go to what those became, by their old ID. */
func relink(_ text: String, _ became: [String: String]) -> String {
    guard !became.isEmpty, text.contains("?task=") else { return text }
    var whole = text as NSString
    for found in taskLink.matches(in: text, range: NSRange(location: 0, length: whole.length)).reversed() {
        if let id = became[whole.substring(with: found.range)] { whole = whole.replacingCharacters(in: found.range, with: id) as NSString }
    }
    return whole as String
}

/** A name to edit, in which links to other tasks are `&` and what those are called. `idIn` knows the addresses of tasks. */
public func toTyped(_ content: String, idIn: (String) -> String?, find: (String) -> Task?) -> (text: String, refs: [Task]) {
    guard content.contains("](") else { return (content, []) }
    let whole = content as NSString
    var text = "", from = 0, refs: [Task] = []
    for found in link.matches(in: content, range: NSRange(location: 0, length: whole.length)) {
        guard let id = idIn(whole.substring(with: found.range(at: 2))) else { continue }
        // One that is gone keeps its name.
        let task = find(id) ?? Task(id: id, projectId: "", content: whole.substring(with: found.range(at: 1)))
        if task.typedName.isEmpty { continue }
        refs.append(task)
        text += whole.substring(with: NSRange(location: from, length: found.range.location - from)) + "&\(task.typedName)"
        from = found.range.location + found.range.length
    }
    return (text + whole.substring(from: from), refs)
}

extension Task {
    /** What it's called, where its name can't have links and such. */
    public var name: String { plainOf(content) }
    /** What to type after `&`, on a single line. */
    public var typedName: String { name.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
}

extension Task {
    /** Whether the name can start with this, without reading it. Markdown and links come first. */
    func canStart(with letter: String) -> Bool { content.first { !$0.isWhitespace }.map { String($0).lowercased() == letter || !($0.isLetter || $0.isNumber) } ?? false }
}

/** A name can't be longer, so links are the first to go. */
public func fitting(_ content: String) -> String { content.utf16.count > 2000 ? plainOf(content) : content }

/**
 * Which tasks one can wait for, as they can't wait for each other. A subtask is left
 * out for as long as what it is part of waits. A new task doesn't have an ID yet.
 */
func waitCandidates(_ tasks: [Task], _ task: Task) -> [Task] { tasks.filter(waitable(tasks, task)) }

/** Tells for each task whether this one can wait for it. */
func waitable(_ tasks: [Task], _ task: Task) -> (Task) -> Bool {
    var followers: [String: [String]] = [:], parents: [String: String] = [:]
    for each in tasks {
        if let other = each.waitsFor { followers[other, default: []].append(each.id) }
        if let parent = each.parentId { followers[parent, default: []].append(each.id); parents[each.id] = parent }
    }
    var left: Set<String> = [], next = [task.id]
    while let id = next.popLast() { if left.insert(id).inserted { next += followers[id] ?? [] } }
    var above = task.parentId
    while let id = above, left.insert(id).inserted { above = parents[id] }
    return { [left] in !$0.isDone && !left.contains($0.id) }
}

extension Overview {
    /** One that a text has a link to, which can be completed. */
    public func mentioned(_ id: String) -> Task? { task(id) ?? data.mentioned.first { $0.id == id }.map { Task(id: id, projectId: "", content: $0.content, completedAt: 1) } }

    /** Tasks to refer to. */
    public func suggestTasks(_ text: String, projectId: String, except own: String? = nil) -> Suggested { find(text, in: open.filter { $0.id != own }, projectId) }

    /** Tasks that one can wait for. */
    public func suggestWaits(_ text: String, projectId: String, for own: String? = nil, parent: String? = nil) -> Suggested {
        let key = [projectId, own, parent]
        if let waitOptions, waitOptions.key == key { return find(text, in: waitOptions.tasks, projectId) }
        let can = waitable(data.tasks, task(own) ?? Task(id: "", projectId: projectId, parentId: parent))
        // Those of an archived project only within that.
        let shown = Set(open.map(\.id)), all = data.tasks.filter { ($0.projectId == projectId || shown.contains($0.id)) && can($0) }
        waitOptions = (key, all)
        return find(text, in: all, projectId)
    }

    /** First those in the same project, and then those that start with the text. */
    private func find(_ text: String, in tasks: [Task], _ projectId: String) -> Suggested {
        let words = wordsOf(text), whole = words.joined(separator: " ")
        var groups: [[Task]] = [[], [], [], []]
        for task in tasks {
            let name = nameToFind(task.content)
            if words.allSatisfy({ name.contains($0) }) { groups[(task.projectId == projectId ? 0 : 2) + (name.hasPrefix(whole) ? 0 : 1)].append(task) }
        }
        var found: [Task] = []
        for group in groups where found.count < mostSuggested { found += group.sorted(by: byPosition).prefix(mostSuggested - found.count) }
        return Suggested(tasks: found, more: groups.reduce(0) { $0 + $1.count } - found.count)
    }

    /** The project of a suggestion, if it's another one. */
    public func place(of task: Task, besides projectId: String?) -> String? { task.projectId == projectId ? nil : project(task.projectId)?.name }
}

public struct Suggested {
    public let tasks: [Task]
    /** How many were left out. */
    public let more: Int
}

/** Nobody looks through more than this. */
private let mostSuggested = 100

/** Names to compare with, by the text that they are from. There can be tens of thousands, at every letter. */
@MainActor private var folded: [String: String] = [:]
@MainActor private func nameToFind(_ content: String) -> String {
    if let name = folded[content] { return name }
    if folded.count > 50_000 { folded = [:] }
    let name = fold(plainOf(content))
    folded[content] = name
    return name
}

extension Space {
    public func link(to task: Task) -> String { linkTo(account.server, task) }
    /** The task that an address is about, if it's one of this server. */
    public func taskIn(_ url: String) -> String? { WobboCore.taskIn(url, server: account.server) }
    /** The page that an address is of, if it's one of this server that the app has. */
    public func pageIn(_ url: String) -> String? { WobboCore.pageIn(url, server: account.server) }
    /** A name as it is in a field. */
    public func typed(_ content: String) -> (text: String, refs: [Task]) { toTyped(content, idIn: taskIn) { state.mentioned($0) } }
}
