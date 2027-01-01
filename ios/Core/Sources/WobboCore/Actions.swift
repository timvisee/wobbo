// Everything the user can change, also while offline. See `web/src/lib/actions.ts`.

import Foundation

private func amount(_ tasks: [Task]) -> String { tasks.count == 1 ? "Task" : "\(tasks.count) tasks" }

extension Space {
    // Tasks.

    /** Add a task. Returns its ID. */
    @discardableResult public func addTask(_ input: Fields, id: String = newId()) -> String {
        let at = now()
        var body = input
        body["id"] = .string(id)
        // A parent decides the project.
        body["project_id"] = JSON(state.task(input["parent_id"]?.text)?.projectId ?? input["project_id"]?.text ?? state.data.inbox?.id)
        body["at"] = .int(at)
        change("POST", "/tasks", body, name: input["content"]?.text) { $0.adding([body], at: at) }
        return id
    }

    private func updateStep(_ task: Task, _ input: Fields) -> Step {
        Step(method: "PATCH", path: "/tasks/\(task.id)", body: input, name: task.content) { $0.changing(task.id, input) }
    }

    public func update(_ task: Task, _ input: Fields) { change([updateStep(task, input)]) }

    /** What to set to take back an input. Leaves the rest alone, as others may change that meanwhile. */
    private func before(_ task: Task, _ input: Fields) -> Fields {
        let all: Fields = [
            "content": .string(task.content), "description": .string(task.description), "priority": JSON(task.priority), "project_id": .string(task.projectId), "section_id": JSON(task.sectionId),
            "parent_id": JSON(task.parentId), "assignee_id": JSON(task.assigneeId), "turns": JSON(task.turns), "labels": JSON(task.labels), "wait_until": JSON(task.waitUntil), "waits_for": JSON(task.waitsFor),
        ] + task.schedule.fields
        var names = Set(input.keys)
        for together in [["due_date", "due_time", "recurrence"], ["wait_until", "waits_for"]] where !names.isDisjoint(with: together) { names.formUnion(together) }
        if input["project_id"] != nil || input["section_id"] != nil { names.formUnion(["project_id", "section_id", "parent_id", "assignee_id", "turns", "waits_for"]) }
        return all.filter { names.contains($0.key) }
    }

    /** Change several tasks. Can be undone when it says what was done. */
    public func update(_ tasks: [Task], done: String, _ input: Fields) {
        let data = state.data
        let moves = input["project_id"] != nil
        // Moving a subtask by itself takes it out of its task.
        let included = moves ? data.withoutSubtasks(tasks) : tasks
        var undo = included.map { task in updateStep(task, before(task, input)) }
        if moves {
            // Also what others lose when these go to another project.
            let below = included.flatMap { data.below($0.id) }
            undo += below.filter { $0.assigneeId != nil || !$0.turns.isEmpty || $0.waitsFor != nil }
                .map { updateStep($0, ["assignee_id": JSON($0.assigneeId), "turns": JSON($0.turns), "waits_for": JSON($0.waitsFor)]) }
            undo += data.waiters(of: Set((included + below).map(\.id))).compactMap { waiter in data.task(waiter.id).map { updateStep($0, ["waits_for": .string(waiter.other)]) } }
        }
        change(included.map { updateStep($0, input) })
        tell("\(amount(tasks)) \(done)") { [weak self] in self?.change(undo) }
    }

    public func move(_ task: Task, to projectId: String, section sectionId: String?) {
        guard task.parentId != nil || task.projectId != projectId || task.sectionId != sectionId, let place = state.section(sectionId)?.name ?? state.project(projectId)?.name else { return }
        update([task], done: "moved to \(place)", ["project_id": .string(projectId), "section_id": JSON(sectionId)])
    }

    public func setSchedule(_ tasks: [Task], _ schedule: Schedule) {
        update(tasks, done: schedule.dueDate.map { "moved to \(inText($0, today: state.today))" } ?? "without a date", schedule.fields)
    }

    /** Hide tasks until a day. */
    public func wait(_ tasks: [Task], until: String?) {
        update(tasks, done: until.map { "hidden until \(inText($0, today: state.today))" } ?? "no longer waiting", until == nil ? ["wait_until": nil, "waits_for": nil] : ["wait_until": JSON(until)])
    }

    private func restoreStep(_ tasks: [Task], _ waiters: [(id: String, other: String)] = []) -> Step {
        Step(method: "POST", path: "/tasks/\(tasks[0].id)/restore", name: tasks[0].content) { data in
            let sections = Set(data.sections.map(\.id))
            return tasks.reduce(data) { all, task in
                guard all.task(task.id) == nil else { return all }
                var all = all, task = task
                if let section = task.sectionId, !sections.contains(section) { task.sectionId = nil }
                if all.task(task.parentId) == nil { task.parentId = nil }
                all.tasks.append(task)
                return all
            }.waitingAgain(waiters)
        }
    }

    /** Restore from the trash, given a task followed by its subtasks. */
    public func restore(_ tasks: [Task]) {
        gone.subtract(tasks.map(\.id))
        change([restoreStep(tasks)])
        tell("Restored to \(state.project(tasks[0].projectId)?.name ?? "its project")")
    }

    public func delete(_ tasks: [Task]) {
        let data = state.data
        let included = data.withoutSubtasks(tasks)
        let undo = included.map { task in
            let all = [task] + data.below(task.id)
            return restoreStep(all, data.waiters(of: Set(all.map(\.id))))
        }
        gone.formUnion(included.map(\.id))
        change(included.map { task in Step(method: "DELETE", path: "/tasks/\(task.id)") { $0.removing(task.id) } })
        tell("\(amount(included)) deleted") { [weak self] in
            self?.gone.subtract(included.map(\.id))
            self?.change(undo)
        }
    }

    /** Gives a way to take it back. */
    @discardableResult public func complete(_ task: Task) -> (() -> Void)? {
        guard let task = state.task(task.id), !task.isDone else { return nil }
        let data = state.data, today = state.today, at = now()
        let below = data.below(task.id)
        let waiters = data.waiters(of: Set(below.map(\.id)).union([task.id]))
        let next = task.recurrence.flatMap { rule in task.dueDate.flatMap { nextOccurrence(rule: rule, due: $0, today: today) } }
        let turn = nextTurn(task, members: data.membersOf(task.projectId))
        change("POST", "/tasks/\(task.id)/complete", ["today": .string(today), "due_date": JSON(task.dueDate), "at": .int(at)], name: task.content) { $0.completing(task.id, today: today, at: at) }

        let ready = waiters.compactMap { state.task($0.id) }.filter { ($0.waitUntil ?? "") <= today }
        let follows = ready.isEmpty ? "" : ready.count == 1 ? ", “\(ready[0].content)” is up next" : ", \(ready.count) more tasks are up next"
        let text = next.map { "Done, \(task.isFlexible ? "again around" : "next up") \(turn.map { "\($0.name), " } ?? "")\(inText($0, today: today))" } ?? "Task completed"
        let undo = { [weak self] in
            guard let self else { return }
            var done = task
            done.completedAt = at
            change([next == nil ? reopenStep(done) : undoOccurrence(task, below, waiters)])
        }
        tell(text + follows, undo: undo)
        return undo
    }

    /** Take back completing an occurrence of a recurring task. */
    private func undoOccurrence(_ task: Task, _ below: [Task], _ released: [(id: String, other: String)]) -> Step {
        let done = below.filter(\.isDone)
        let body: Fields = [
            "done": .array(done.map { .object(["id": .string($0.id), "completed_at": JSON($0.completedAt)]) }), "assignee_id": JSON(task.assigneeId), "wait_until": JSON(task.waitUntil),
            "released": .array(released.map { .array([.string($0.id), .string($0.other)]) }),
        ]
        return Step(method: "POST", path: "/tasks/\(task.id)/reopen?due_date=\(task.dueDate ?? "")", body: body, name: task.content) { data in
            data.mapTasks { each in
                if each.id == task.id {
                    (each.dueDate, each.recurrence, each.lastDoneAt, each.waitUntil) = (task.dueDate, task.recurrence, task.lastDoneAt, task.waitUntil)
                    if !each.turns.isEmpty { each.assigneeId = task.assigneeId }
                } else if let before = done.first(where: { $0.id == each.id }) { each.completedAt = before.completedAt }
            }.waitingAgain(released)
        }
    }

    private func reopenStep(_ task: Task) -> Step {
        Step(method: "POST", path: "/tasks/\(task.id)/reopen", name: task.content) { before in
            var data = before
            if data.task(task.id) == nil { data.tasks.append(task) }
            let along = Set(data.below(task.id).filter { $0.completedAt == task.completedAt }.map(\.id) + data.above(task).map(\.id) + [task.id])
            return data.mapTasks { if along.contains($0.id) { $0.completedAt = nil } }
        }
    }

    /** Its parents are reopened too. */
    public func reopen(_ task: Task) {
        change([reopenStep(task)])
        tell("Task reopened")
    }

    /** Put tasks that are on screen in another order. */
    public func reorder(_ shown: [String]) {
        let ids = withHidden(shown, tasks: state.data.tasks)
        change("POST", "/tasks/reorder", ["ids": JSON(ids)]) { data in
            let places = Dictionary(ids.enumerated().map { ($1, Double($0)) }, uniquingKeysWith: { first, _ in first })
            return data.mapTasks { if let place = places[$0.id] { $0.position = place } }
        }
    }

    // Comments.

    public func addComment(_ task: Task, _ content: String) { addComment(taskId: task.id, content) }
    /** It may be about a task that isn't here yet. */
    public func addComment(taskId: String, _ content: String) {
        let comment = Comment(id: newId(), userId: state.me, userName: state.user?.name, content: content, createdAt: now())
        change("POST", "/tasks/\(taskId)/comments", ["id": .string(comment.id), "at": .int(comment.createdAt), "content": .string(content)], name: content) { $0.changingComments(taskId, by: 1) { $0.append(comment) } }
    }

    public func deleteComment(_ task: Task, _ id: String) {
        change("DELETE", "/comments/\(id)") { $0.changingComments(task.id, by: -1) { $0.removeAll { $0.id == id } } }
    }

    // Projects.

    @discardableResult public func addProject(name: String, color: String, layout: String = "list") -> String {
        let project = Project(id: newId(), name: name, ownerId: state.me, color: color, layout: layout)
        change("POST", "/projects", ["id": .string(project.id), "name": .string(name), "color": .string(color), "layout": .string(layout)], name: name) { $0.adding(project) }
        return project.id
    }

    public func update(_ project: Project, _ input: Fields) {
        change("PATCH", "/projects/\(project.id)", input, name: project.name) { data in
            var data = data
            for i in data.projects.indices where data.projects[i].id == project.id { data.projects[i] = data.projects[i].with(input) }
            return data
        }
    }

    public func delete(_ project: Project) { change("DELETE", "/projects/\(project.id)", name: project.name) { $0.withoutProject(project.id) } }

    public func addSection(to projectId: String, name: String) {
        let id = newId()
        change("POST", "/projects/\(projectId)/sections", ["id": .string(id), "name": .string(name)], name: name) { data in
            var data = data
            data.sections.append(ProjectSection(id: id, projectId: projectId, name: name, position: afterLast(data.sectionsOf(projectId).map(\.position))))
            return data
        }
    }

    public func rename(_ section: ProjectSection, to name: String) {
        change("PATCH", "/sections/\(section.id)", ["name": .string(name)], name: name) { data in
            var data = data
            for i in data.sections.indices where data.sections[i].id == section.id { data.sections[i].name = name }
            return data
        }
    }

    public func delete(_ section: ProjectSection) {
        change("DELETE", "/sections/\(section.id)", name: section.name) { data in
            var data = data
            data.sections.removeAll { $0.id == section.id }
            data.tasks.removeAll { $0.sectionId == section.id }
            return data
        }
    }

    // The account.

    /** Change the look for everyone. A new picture comes along. */
    public func setLook(_ project: Project, _ look: Look?, picture: Data? = nil) {
        func save(_ look: Look?, _ picture: Data?) {
            var input: Fields = ["look": look.map { .object($0.fields) } ?? .null]
            if let picture { input["data"] = .string(picture.base64EncodedString()) }
            change("PUT", "/projects/\(project.id)/look", input, name: "the look of \(project.name)") { data in
                var data = data
                data.projects = data.projects.map { each in
                    var each = each
                    if each.id == project.id { each.look = look }
                    return each
                }
                return data
            }
        }
        if let picture, let image = look?.image { keepPicture(image, picture) }
        save(look, picture)
        // The server only keeps the picture in use, so that can't come back.
        let before = project.look
        tell("Look saved", undo: before?.image == nil || before?.image == look?.image ? { save(before, nil) } : nil)
    }

    public func updateSettings(_ input: Fields) {
        change("PATCH", "/me", ["settings": .object(input)], name: "your settings") { data in
            var data = data
            data.user?.settings.merge(input) { $1 }
            return data
        }
    }

    public func changeView(_ page: Page, _ view: ViewOptions, _ project: Project? = nil) {
        let changes = JSON.object(page.changes(view))
        if let project { update(project, ["view": changes]) } else { updateSettings(["views": .object(state.settings.views + [page.rawValue: changes])]) }
    }
}
