// Everything the user can change, also while offline. See `web/src/lib/actions.ts`.

import Foundation

private func amount(_ tasks: [Task]) -> String { tasks.count == 1 ? "Task" : "\(tasks.count) tasks" }

extension Space {
    // Tasks.

    /** Add a task. Returns its ID. */
    @discardableResult public func addTask(_ input: Fields, id: String = newId(), at: Int64 = now()) -> String {
        var body = input
        body["id"] = .string(id)
        // A parent decides the project.
        body["project_id"] = JSON(state.task(input["parent_id"]?.text)?.projectId ?? input["project_id"]?.text ?? state.data.inbox?.id)
        body["at"] = .int(at)
        change("POST", "/tasks", body, name: input["content"]?.text) { $0.adding([body], at: at) }
        return id
    }

    /** Add a list. */
    @discardableResult public func addTasks(_ inputs: [Fields]) -> [String] {
        let at = now(), ids = inputs.map { _ in newId() }
        change(zip(inputs, ids).map { input, id in
            let place = state.task(input["parent_id"]?.text)?.projectId ?? input["project_id"]?.text ?? state.data.inbox?.id
            let body = input + ["id": .string(id), "project_id": JSON(place), "at": .int(at)]
            return Step(method: "POST", path: "/tasks", body: body, name: input["content"]?.text) { $0.adding([body], at: at) }
        })
        return ids
    }

    /** Move tasks that were just added above another one, those that are in the same place. */
    public func placeBefore(_ added: [String], _ other: String) {
        guard let next = state.task(other) else { return }
        let ids = added.filter { id in state.task(id).map { $0.projectId == next.projectId && $0.sectionId == next.sectionId && $0.parentId == next.parentId } ?? false }
        if ids.isEmpty { return }
        // Without groups, sections are mixed.
        let mixed = next.parentId == nil && state.project(next.projectId).map { state.options(.project, $0).group == .none } ?? false
        let list = state.data.tasks.filter { !ids.contains($0.id) && !$0.isDone && $0.projectId == next.projectId && (mixed || $0.sectionId == next.sectionId) && $0.parentId == next.parentId }
        reorder(state.sorted(list, ViewOptions(sort: .manual, group: .none)).flatMap { $0.id == other ? ids + [other] : [$0.id] })
    }

    private func updateStep(_ task: Task, _ input: Fields) -> Step {
        Step(method: "PATCH", path: "/tasks/\(task.id)", body: input, name: task.content) { $0.changing(task.id, input) }
    }

    public func update(_ task: Task, _ input: Fields) { change([updateStep(task, input)]) }

    private func everything(of task: Task) -> Fields {
        [
            "content": .string(task.content), "description": .string(task.description), "priority": JSON(task.priority), "project_id": .string(task.projectId), "section_id": JSON(task.sectionId),
            "parent_id": JSON(task.parentId), "assignee_id": JSON(task.assigneeId), "turns": JSON(task.turns), "labels": JSON(task.labels), "wait_until": JSON(task.waitUntil), "waits_for": JSON(task.waitsFor),
        ] + task.schedule.fields
    }

    /** What to set to take back an input. Leaves the rest alone, as others may change that meanwhile. */
    private func before(_ task: Task, _ input: Fields) -> Fields {
        let all = everything(of: task)
        var names = Set(input.keys)
        for together in [["due_date", "due_time", "recurrence"], ["wait_until", "waits_for"]] where !names.isDisjoint(with: together) { names.formUnion(together) }
        if input["project_id"] != nil || input["section_id"] != nil { names.formUnion(["project_id", "section_id", "parent_id", "assignee_id", "turns"]) }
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
            // Also for what is below these.
            undo += included.flatMap { data.below($0.id) }.filter { $0.assigneeId != nil || !$0.turns.isEmpty }.map { updateStep($0, ["assignee_id": JSON($0.assigneeId), "turns": JSON($0.turns)]) }
        }
        change(included.map { updateStep($0, input) })
        tell("\(amount(tasks)) \(done)") { [weak self] in self?.change(undo) }
    }

    public func move(_ task: Task, to projectId: String, section sectionId: String?) { move([task], to: projectId, section: sectionId) }
    public func move(_ tasks: [Task], to projectId: String, section sectionId: String?) {
        let moving = tasks.filter { $0.parentId != nil || $0.projectId != projectId || $0.sectionId != sectionId }
        guard !moving.isEmpty, let place = state.section(sectionId)?.name ?? state.project(projectId)?.name else { return }
        update(moving, done: "moved to \(place)", ["project_id": .string(projectId), "section_id": JSON(sectionId)])
    }

    public func setSchedule(_ tasks: [Task], _ schedule: Schedule) {
        update(tasks, done: schedule.dueDate.map { "moved to \(inText($0, today: state.today))" } ?? "without a date", schedule.fields)
    }

    /** Hide tasks until a day. */
    public func wait(_ tasks: [Task], until: String?) {
        update(tasks, done: until.map { "hidden until \(inText($0, today: state.today))" } ?? "no longer waiting", until == nil ? ["wait_until": nil, "waits_for": nil] : ["wait_until": JSON(until)])
    }

    /** Only one of both, for what waits for a day and for another task. */
    public func stopWaiting(_ task: Task, for what: String) { update([task], done: "changed", [what: nil]) }

    /** Hide a task until another one is done. */
    public func wait(_ task: Task, for other: Task) { update([task], done: "waits for “\(other.name)”", ["waits_for": .string(other.id)]) }

    /** Which tasks it can wait for, as they can't wait for each other. */
    public func waitCandidates(for task: Task) -> [Task] { WobboCore.waitCandidates(state.data.tasks, task) }

    /** Change which labels several tasks have, without touching the others. */
    public func changeLabels(_ tasks: [Task], add: [String], remove: [String]) {
        change(tasks.compactMap { state.task($0.id) }.map { task in updateStep(task, ["labels": JSON(task.labels.filter { !remove.contains($0) } + add.filter { !task.labels.contains($0) })]) })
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

    /** Delete what was only just added. */
    public func takeBack(_ ids: [String]) {
        change(ids.filter { state.task($0) != nil }.map { id in Step(method: "DELETE", path: "/tasks/\(id)") { $0.removing(id) } })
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
    @discardableResult public func complete(_ task: Task) -> (() -> Void)? { complete([task], told: nil) }
    @discardableResult public func complete(_ tasks: [Task]) -> (() -> Void)? { complete(tasks, told: nil) }

    /** Complete a repeating task for good, instead of moving it to the next time. */
    public func completeForever(_ task: Task) {
        update(task, ["recurrence": nil])
        complete([task], told: "Completed for good", undoing: updateStep(task, ["recurrence": JSON(task.recurrence)]))
    }

    @discardableResult func complete(_ tasks: [Task], told: String?, undoing: Step? = nil, /** When, if that was before. */ at earlier: Int64? = nil) -> (() -> Void)? {
        let data = state.data, today = earlier.map { localDate(ms: $0) } ?? state.today, at = earlier ?? now()
        let all = data.withoutSubtasks(tasks.compactMap { state.task($0.id) }.filter { !$0.isDone }).map { task in
            let below = data.below(task.id)
            return (
                task: task, below: below, waiters: data.waiters(of: Set(below.map(\.id)).union([task.id])),
                next: task.recurrence.flatMap { rule in task.dueDate.flatMap { nextOccurrence(rule: rule, due: $0, today: today) } }, turn: nextTurn(task, members: data.membersOf(task.projectId))
            )
        }
        guard let first = all.first else { return nil }
        change(all.map { done in
            Step(method: "POST", path: "/tasks/\(done.task.id)/complete", body: ["today": .string(today), "due_date": JSON(done.task.dueDate), "at": .int(at)], name: done.task.content) { $0.completing(done.task.id, today: today, at: at) }
        })

        let ready = all.flatMap(\.waiters).compactMap { state.task($0.id) }.filter { !$0.isDone && ($0.waitUntil ?? "") <= today }
        let follows = ready.isEmpty ? "" : ready.count == 1 ? ", “\(ready[0].name)” is up next" : ", \(ready.count) more tasks are up next"
        var text = told ?? "\(amount(all.map(\.task))) completed"
        if all.count == 1, let next = first.next { text = "Done, \(first.turn.map { "\($0.name) is next, " } ?? (first.task.isFlexible ? "again " : "next up "))\(first.task.isFlexible ? "around " : "")\(inText(next, today: today))" }
        let undo = { [weak self] in
            guard let self else { return }
            change(all.map { done in
                if done.next != nil { return undoOccurrence(done.task, done.below, done.waiters) }
                var task = done.task
                task.completedAt = at
                return reopenStep(task, own: true)
            } + [undoing].compactMap { $0 })
        }
        tell(text + follows, undo: undo)
        return undo
    }

    /** Copy a task with what is left of its subtasks. */
    @discardableResult public func duplicate(_ task: Task) -> String {
        let within = Set(state.data.below(task.id).map(\.id))
        var copies: [String: String] = [:]
        func copied(_ each: Task) -> [Task] { [each] + state.subtasks(of: each.id).filter { !$0.isDone }.flatMap(copied) }
        // Links to others keep going to the original.
        let ids = Dictionary(copied(task).map { ($0.id, newId()) }) { $1 }
        func copy(_ original: Task, _ parentId: String?) {
            var input = everything(of: original)
            input["parent_id"] = JSON(parentId)
            // Copied subtasks wait for each other, as far as those are added before.
            if let other = original.waitsFor, within.contains(other) { input["waits_for"] = JSON(copies[other]) }
            (input["content"], input["description"]) = (.string(relink(original.content, ids)), .string(relink(original.description, ids)))
            let id = addTask(input, id: ids[original.id]!)
            copies[original.id] = id
            for next in state.subtasks(of: original.id) where !next.isDone { copy(next, id) }
        }
        copy(task, task.parentId)
        tell("Task copied")
        return copies[task.id]!
    }

    /** Take back completing an occurrence of a recurring task. */
    private func undoOccurrence(_ task: Task, _ below: [Task], _ released: [(id: String, other: String)]) -> Step {
        let done = below.filter(\.isDone)
        let body: Fields = [
            "done": .array(done.map { .object(["id": .string($0.id), "completed_at": JSON($0.completedAt)]) }), "assignee_id": JSON(task.assigneeId), "wait_until": JSON(task.waitUntil),
            "released": .array(released.map { .array([.string($0.id), .string($0.other)]) }),
        ]
        return Step(method: "POST", path: "/tasks/\(task.id)/reopen?due_date=\(task.dueDate ?? "")&own=true", body: body, name: task.content) { data in
            data.mapTasks { each in
                if each.id == task.id {
                    (each.dueDate, each.recurrence, each.lastDoneAt, each.waitUntil) = (task.dueDate, task.recurrence, task.lastDoneAt, task.waitUntil)
                    if !each.turns.isEmpty { each.assigneeId = task.assigneeId }
                } else if let before = done.first(where: { $0.id == each.id }) { each.completedAt = before.completedAt }
            }.waitingAgain(released)
        }
    }

    /** Only if it's our `own`, when undoing that. Someone else may have done it for real meanwhile. */
    private func reopenStep(_ task: Task, own: Bool = false) -> Step {
        Step(method: "POST", path: "/tasks/\(task.id)/reopen\(own ? "?own=true" : "")", name: task.content) { before in
            var data = before
            if data.task(task.id) == nil { data.tasks.append(task) }
            let along = Set(data.below(task.id).filter { $0.completedAt == task.completedAt }.map(\.id) + data.above(task).map(\.id) + [task.id])
            return data.mapTasks { if along.contains($0.id) { $0.completedAt = nil } }
        }
    }

    /** Complete a task again as it was, without moving on when it repeats. */
    private func completeAgain(_ task: Task) -> Step {
        let body: Fields = ["today": .string(state.today), "due_date": JSON(task.dueDate), "at": JSON(task.completedAt), "again": true]
        return Step(method: "POST", path: "/tasks/\(task.id)/complete", body: body, name: task.content) { data in
            let along = Set(data.below(task.id).map(\.id) + [task.id])
            return data.mapTasks { if along.contains($0.id) { $0.completedAt = $0.completedAt ?? task.completedAt } }
        }
    }

    /** Its parents are reopened too. Those can be among `others`, as completed ones are loaded apart. */
    public func reopen(_ task: Task, others: [Task] = []) {
        // Completing one also completes what is below it, so the highest is enough for those that were done together.
        var chain = [task]
        while chain.count < maxLevels * 2, let id = chain.last!.parentId, let parent = state.task(id) ?? others.first(where: { $0.id == id }), parent.isDone { chain.append(parent) }
        let again = chain.enumerated().filter { i, each in i + 1 == chain.count || chain[i + 1].completedAt != each.completedAt }.map(\.element)
        change([reopenStep(task)])
        tell("Task reopened") { [weak self] in
            guard let self else { return }
            change(again.map(completeAgain))
        }
    }

    /** Put tasks that are on screen in another order. */
    public func reorder(_ shown: [String], moved: String? = nil) {
        let ids = withHidden(shown, tasks: state.data.tasks, moved: moved)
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
            for i in data.projects.indices where data.projects[i].id == project.id { data.projects[i] = data.projects[i].changed(input) }
            return data
        }
    }

    /** Put some projects in another order, which leaves those between them where they are. */
    public func reorderProjects(_ shown: [String]) {
        let wanted = Set(shown)
        var next = shown.makeIterator()
        let ids = state.data.projects.sorted { $0.position < $1.position }.map { wanted.contains($0.id) ? next.next()! : $0.id }
        change("POST", "/projects/reorder", ["ids": JSON(ids)]) { data in
            let places = Dictionary(ids.enumerated().map { ($1, Double($0)) }, uniquingKeysWith: { first, _ in first })
            var data = data
            for i in data.projects.indices { if let place = places[data.projects[i].id] { data.projects[i].position = place } }
            return data
        }
    }

    /** Without a word about it. */
    func discard(_ project: Project) { change([Step(method: "DELETE", path: "/projects/\(project.id)", name: project.name) { $0.withoutProject(project.id) }]) }

    public func delete(_ project: Project) {
        let before = state.data, place = before.projects.firstIndex { $0.id == project.id } ?? 0
        let step = Step(method: "DELETE", path: "/projects/\(project.id)", name: project.name) { $0.withoutProject(project.id) }
        changeLater(step, done: "“\(project.name)” deleted") { data in
            guard !data.projects.contains(where: { $0.id == project.id }) else { return data }
            var data = data
            data.projects.insert(project, at: min(place, data.projects.count))
            data.sections += before.sections.filter { $0.projectId == project.id }
            data.tasks += before.tasks.filter { $0.projectId == project.id }
            return data
        }
    }

    /** At the end, or in front of another. */
    public func addSection(to projectId: String, name: String, before other: String? = nil) {
        let id = newId()
        change("POST", "/projects/\(projectId)/sections", ["id": .string(id), "name": .string(name)], name: name) { data in
            var data = data
            data.sections.append(ProjectSection(id: id, projectId: projectId, name: name, position: afterLast(data.allSectionsOf(projectId).map(\.position))))
            return data
        }
        if let other { moveSection(id, before: other, in: projectId) }
    }

    /** Put a section in front of another one, or at the end. */
    public func moveSection(_ id: String, before other: String?, in projectId: String) {
        var ids = state.sections(of: projectId).map(\.id).filter { $0 != id }
        ids.insert(id, at: other.flatMap(ids.firstIndex(of:)) ?? ids.count)
        if ids != state.sections(of: projectId).map(\.id) { reorderSections(of: projectId, ids) }
    }

    public func rename(_ section: ProjectSection, to name: String) {
        change("PATCH", "/sections/\(section.id)", ["name": .string(name)], name: name) { data in
            var data = data
            for i in data.sections.indices where data.sections[i].id == section.id { data.sections[i].name = name }
            return data
        }
    }

    /** Put sections in another order. Leaves those that are archived where they are. */
    public func reorderSections(of projectId: String, _ ids: [String]) {
        change("POST", "/projects/\(projectId)/sections/reorder", ["ids": JSON(ids)]) { data in
            var data = data
            for i in data.sections.indices { if let place = ids.firstIndex(of: data.sections[i].id) { data.sections[i].position = Double(place) } }
            return data
        }
    }

    /** Put a project away with its tasks, or bring it back. */
    public func archive(_ project: Project, _ archived: Bool) {
        update(project, ["archived": .bool(archived)])
        tell("“\(project.name)” \(archived ? "archived" : "is back")") { [weak self] in self?.update(project, ["archived": .bool(!archived)]) }
    }

    public func archive(_ section: ProjectSection, _ archived: Bool = true) {
        change("PATCH", "/sections/\(section.id)", ["archived": .bool(archived)], name: section.name) { data in
            var data = data
            for i in data.sections.indices where data.sections[i].id == section.id { data.sections[i].archived = archived }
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

    /** Change the look for everyone, or only for this user. A new picture comes along. */
    public func setLook(_ project: Project, _ look: Look?, onlyMe: Bool, picture: Data? = nil) {
        func save(_ method: String, _ path: String, _ input: Fields?, _ apply: @escaping @Sendable (Project) -> Project) {
            change(method, "/projects/\(project.id)/\(path)", input, name: "the look of \(project.name)") { data in
                var data = data
                data.projects = data.projects.map { $0.id == project.id ? apply($0) : $0 }
                return data
            }
        }
        func input(_ look: Look?, _ picture: Data?) -> Fields {
            var input: Fields = ["look": look.map { .object($0.fields) } ?? .null]
            if let picture { input["data"] = .string(picture.base64EncodedString()) }
            return input
        }
        func saveShared(_ look: Look?, _ picture: Data? = nil) { save("PUT", "look", input(look, picture)) { $0.withSharedLook(look) } }
        func saveOwn(_ look: Look?, _ picture: Data? = nil) { save("PUT", "own-look", input(look, picture)) { $0.withOwnLook(look) } }
        func dropOwn() { save("DELETE", "own-look", nil) { $0.withoutOwnLook() } }

        if let picture, let image = look?.image { keepPicture(image, picture) }
        let before = project.lookForAll, own = project.look
        // The same as the others isn't a look of their own.
        if !onlyMe { saveShared(look, picture) } else if look == before { dropOwn() } else { saveOwn(look, picture) }
        // The server only keeps the pictures in use, so those can't come back.
        // Their own picture becomes that of everyone, and would go with it.
        let isOwnLost = project.ownLook && own?.image != nil && (!onlyMe || own?.image != look?.image)
        let lost = isOwnLost || (!onlyMe && before?.image != nil && before?.image != look?.image)
        tell("Look saved", undo: lost ? nil : {
            if !onlyMe { saveShared(before) }
            if project.ownLook { saveOwn(own) } else if onlyMe { dropOwn() }
        })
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
