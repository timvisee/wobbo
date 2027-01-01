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

/** A name can't be longer, so links are the first to go. */
public func fitting(_ content: String) -> String { content.utf16.count > 2000 ? plainOf(content) : content }

/**
 * Which tasks one can wait for, as they can't wait for each other. A subtask is left
 * out for as long as what it is part of waits. A new task doesn't have an ID yet.
 */
func waitCandidates(_ tasks: [Task], _ task: Task) -> [Task] {
    var followers: [String: [String]] = [:], parents: [String: String] = [:]
    for each in tasks {
        if let other = each.waitsFor { followers[other, default: []].append(each.id) }
        if let parent = each.parentId { followers[parent, default: []].append(each.id); parents[each.id] = parent }
    }
    var left: Set<String> = [], next = [task.id]
    while let id = next.popLast() { if left.insert(id).inserted { next += followers[id] ?? [] } }
    var above = task.parentId
    while let id = above, left.insert(id).inserted { above = parents[id] }
    return tasks.filter { !$0.isDone && $0.projectId == task.projectId && !left.contains($0.id) }
}

extension Overview {
    /** One that a text has a link to, which can be completed. */
    public func mentioned(_ id: String) -> Task? { task(id) ?? data.mentioned.first { $0.id == id }.map { Task(id: id, projectId: "", content: $0.content, completedAt: 1) } }

    /** Tasks to refer to, starting with those in the same project. */
    public func suggestTasks(_ text: String, projectId: String, except own: String? = nil) -> [Task] {
        let found = matching(open.filter { $0.id != own }, text)
        return Array((found.filter { $0.projectId == projectId }.sorted(by: byPosition) + found.filter { $0.projectId != projectId }.sorted(by: byPosition)).prefix(20))
    }

    /** Tasks that one can wait for. */
    public func suggestWaits(_ text: String, projectId: String, for own: String? = nil, parent: String? = nil) -> [Task] {
        Array(matching(waitCandidates(data.tasks, task(own) ?? Task(id: "", projectId: projectId, parentId: parent)), text).sorted(by: byPosition).prefix(20))
    }

    private func matching(_ tasks: [Task], _ text: String) -> [Task] {
        let words = wordsOf(text)
        return words.isEmpty ? tasks : tasks.filter { task in let name = fold(task.name); return words.allSatisfy { name.contains($0) } }
    }
}

extension Space {
    public func link(to task: Task) -> String { linkTo(account.server, task) }
    /** The task that an address is about, if it's one of this server. */
    public func taskIn(_ url: String) -> String? { WobboCore.taskIn(url, server: account.server) }
    /** A name as it is in a field. */
    public func typed(_ content: String) -> (text: String, refs: [Task]) { toTyped(content, idIn: taskIn) { state.mentioned($0) } }
}
