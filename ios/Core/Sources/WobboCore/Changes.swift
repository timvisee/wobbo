// What changes do to the state. Each of these predicts what the server is going to
// do. The state is loaded again after, so a prediction only has to be right enough
// until then. See `web/src/lib/actions.ts`.

import Foundation

/** A UUIDv7. */
public func newId() -> String {
    var bytes = (0..<16).map { _ in UInt8.random(in: .min ... .max) }
    let time = UInt64(now())
    for i in 0..<6 { bytes[i] = UInt8(truncatingIfNeeded: time >> (40 - i * 8)) }
    bytes[6] = bytes[6] & 0x0f | 0x70
    bytes[8] = bytes[8] & 0x3f | 0x80
    let hex = Array(bytes.map { String(format: "%02x", $0) }.joined())
    return [hex[0..<8], hex[8..<12], hex[12..<16], hex[16..<20], hex[20..<32]].map { String($0) }.joined(separator: "-")
}

func afterLast(_ positions: [Double]) -> Double { max(0, positions.max() ?? 0) + 1 }

extension Snapshot {
    func mapTasks(_ change: (inout Task) -> Void) -> Snapshot {
        var result = self
        for i in result.tasks.indices { change(&result.tasks[i]) }
        return result
    }

    /** Leave out who isn't in the project. Nobody takes turns alone. */
    func keepMembers(_ turns: [String], _ projectId: String) -> [String] {
        let left = turns.filter { person(projectId, $0) != nil }
        return left.count > 1 ? left : []
    }

    /** Add tasks, given parents first. */
    func adding(_ inputs: [Fields], at: Int64) -> Snapshot {
        var result = self
        var position = afterLast(tasks.map(\.position))
        for input in inputs {
            guard let id = input["id"]?.text, result.task(id) == nil else { continue }
            // Fields that are not part of a task are ignored, such as when it was added.
            var task = Task(id: id, projectId: inbox?.id ?? "", createdBy: user?.id, position: position, createdAt: at).with(input.filter { $0.key != "at" && $0.value != .null })
            if let parent = result.task(task.parentId) { (task.projectId, task.sectionId) = (parent.projectId, parent.sectionId) }
            result.tasks.append(task)
            position += 1
        }
        return result
    }

    func changing(_ id: String, _ input: Fields) -> Snapshot {
        guard let before = task(id) else { return self }
        var after = before.with(input)
        if after.dueDate == nil { (after.dueTime, after.recurrence) = (nil, nil) }
        let moves = after.projectId != before.projectId || (input["section_id"] != nil && after.sectionId != before.sectionId)
        if !moves { return mapTasks { if $0.id == id { $0 = after } } }
        if input["parent_id"]?.text == nil { after.parentId = nil }
        let along = Set(below(id).map(\.id)).union([id])
        let moved = mapTasks { task in
            guard along.contains(task.id) else { return }
            if task.id == id { task = after }
            (task.projectId, task.sectionId) = (after.projectId, after.sectionId)
            if person(after.projectId, task.assigneeId) == nil { task.assigneeId = nil }
            task.turns = keepMembers(task.turns, after.projectId)
        }
        // Tasks can only wait for others in their project.
        let projects = Dictionary(moved.tasks.map { ($0.id, $0.projectId) }, uniquingKeysWith: { first, _ in first })
        return moved.mapTasks { if let other = $0.waitsFor, let project = projects[other], project != $0.projectId { $0.waitsFor = nil } }
    }

    func removing(_ id: String) -> Snapshot {
        let all = Set(below(id).map(\.id)).union([id])
        var result = mapTasks { if let other = $0.waitsFor, all.contains(other) { $0.waitsFor = nil } }
        result.tasks.removeAll { all.contains($0.id) }
        return result
    }

    func completing(_ id: String, today: String, at: Int64) -> Snapshot {
        guard let task = task(id) else { return self }
        let below = Set(below(id).map(\.id))
        guard let rule = task.recurrence, let due = task.dueDate, let next = nextOccurrence(rule: rule, due: due, today: today) else {
            return mapTasks {
                if $0.id == id { $0.lastDoneAt = at }
                if $0.id == id || below.contains($0.id) { $0.completedAt = $0.completedAt ?? at }
            }
        }
        let turn = nextTurn(task, members: membersOf(task.projectId))
        return mapTasks { each in
            if each.id == id {
                // Waits as long before its date as this one did.
                each.waitUntil = movedAlong(each.waitUntil, from: due, to: next)
                (each.recurrence, each.dueDate, each.lastDoneAt) = (ruleAfter(rule, due: due, next: next), next, at)
                each.assigneeId = turn?.id ?? each.assigneeId
            } else if below.contains(each.id) {
                each.completedAt = nil
            } else if let other = each.waitsFor, other == id || below.contains(other) {
                each.waitsFor = nil
            }
        }
    }

    func waitingAgain(_ waiters: [(id: String, other: String)]) -> Snapshot {
        mapTasks { task in if task.waitsFor == nil, let waiter = waiters.first(where: { $0.id == task.id }) { task.waitsFor = waiter.other } }
    }

    /** Which other tasks wait for one of these. */
    func waiters(of ids: Set<String>) -> [(id: String, other: String)] {
        tasks.compactMap { task in task.waitsFor.flatMap { ids.contains($0) && !ids.contains(task.id) ? (task.id, $0) : nil } }
    }

    /** Subtasks go along with their task, so leave them out when that is included. */
    func withoutSubtasks(_ tasks: [Task]) -> [Task] {
        let ids = Set(tasks.map(\.id))
        return tasks.filter { task in !above(task).contains { ids.contains($0.id) } }
    }

    func adding(_ project: Project) -> Snapshot {
        guard let user else { return self }
        var (result, project) = (self, project)
        (project.ownerId, project.position) = (user.id, afterLast(projects.map(\.position)))
        result.projects.append(project)
        result.members[project.id] = [Member(id: user.id, name: user.name, email: user.email)]
        return result
    }

    func withoutProject(_ id: String) -> Snapshot {
        var result = self
        result.projects.removeAll { $0.id == id }
        result.sections.removeAll { $0.projectId == id }
        result.tasks.removeAll { $0.projectId == id }
        return result
    }

    func changingComments(_ taskId: String, by: Int, _ change: (inout [Comment]) -> Void) -> Snapshot {
        var result = mapTasks { if $0.id == taskId { $0.commentCount += by } }
        change(&result.comments[taskId, default: []])
        return result
    }
}

/**
 * Makes changes again in a state from before them. Only for the last moment before
 * the app closed, so it knows what people do most.
 */
func replay(_ start: Snapshot, _ changes: [Change]) -> Snapshot {
    changes.reduce(start) { data, change in
        let parts = change.path.split(separator: "/").map(String.init)
        guard parts.first == "tasks" else { return data }
        let body = change.body?.fields ?? [:]
        if change.method == "POST", parts.count == 1 { return data.adding([body], at: change.at) }
        guard parts.count > 1, let task = data.task(parts[1]) else { return data }
        switch (change.method, parts.count > 2 ? parts[2] : nil) {
        case ("PATCH", nil): return data.changing(task.id, body)
        case ("DELETE", nil): return data.removing(task.id)
        case ("POST", "complete") where task.dueDate == body["due_date"]?.text: return data.completing(task.id, today: body["today"]?.text ?? localDate(ms: change.at), at: change.at)
        default: return data
        }
    }
}

/** Until when to wait for the next time. Later than it was due makes no sense anymore. */
func movedAlong(_ waitUntil: String?, from due: String, to next: String) -> String? { waitUntil.flatMap { $0 <= due ? addDays(next, -daysBetween($0, due)) : nil } }
