// Ways to look things up in the state, see `web/src/lib/store.svelte.ts`. It holds
// everything the user can see, so that most of the app works without the server.

import Foundation

extension Snapshot {
    func task(_ id: String?) -> Task? { id.flatMap { id in tasks.first { $0.id == id } } }
    func membersOf(_ projectId: String) -> [Member] { members[projectId] ?? [] }
    func person(_ projectId: String, _ id: String?) -> Member? { membersOf(projectId).first { $0.id == id } }
    func sectionsOf(_ projectId: String) -> [ProjectSection] { allSectionsOf(projectId).filter { !$0.archived } }
    /** Also those that are archived. */
    func allSectionsOf(_ projectId: String) -> [ProjectSection] { sections.filter { $0.projectId == projectId }.sorted { $0.position < $1.position } }
    public var inbox: Project? { projects.first(where: \.isInbox) }

    /** Everything below a task, parents first. */
    func below(_ id: String) -> [Task] {
        let children = Dictionary(grouping: tasks.filter { $0.parentId != nil }.sorted(by: byPosition), by: { $0.parentId! })
        func list(_ id: String, _ level: Int) -> [Task] { level > maxLevels * 2 ? [] : (children[id] ?? []).flatMap { [$0] + list($0.id, level + 1) } }
        return list(id, 0)
    }

    /** What a task is part of, starting at the top. */
    func above(_ task: Task) -> [Task] {
        var found: [Task] = []
        var next = self.task(task.parentId)
        while let each = next, found.count < maxLevels * 2 {
            found.insert(each, at: 0)
            next = self.task(each.parentId)
        }
        return found
    }
}

/** The state on a day, with what follows from it. */
@MainActor public final class Overview {
    public let data: Snapshot
    public let today: String

    /** What one waits for doesn't change while typing, and going through all tasks takes a while. */
    var waitOptions: (key: [String?], tasks: [Task])?

    /** Projects that are only there to change a template, for a server that doesn't say so. */
    let drafts: Set<String>

    public init(_ data: Snapshot, today: String, drafts: Set<String> = []) {
        self.data = data
        self.drafts = drafts
        self.today = today
    }

    public var user: User? { data.user }
    public var me: String { data.user?.id ?? "" }
    public lazy var settings = Settings(fields: data.user?.settings ?? [:])
    public var accent: String { settings.accent ?? data.server.accent }
    public var hour12: Bool { settings.timeFormat == "12" || (settings.timeFormat != "24" && deviceHour12) }

    private lazy var tasksById = Dictionary(data.tasks.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    private lazy var projectsById = Dictionary(data.projects.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    public func task(_ id: String?) -> Task? { id.flatMap { tasksById[$0] } }
    public func project(_ id: String?) -> Project? { id.flatMap { projectsById[$0] } }
    public func section(_ id: String?) -> ProjectSection? { id.flatMap { id in data.sections.first { $0.id == id } } }
    public func sections(of projectId: String) -> [ProjectSection] { data.sectionsOf(projectId) }
    public func archivedSections(of projectId: String) -> [ProjectSection] { data.allSectionsOf(projectId).filter(\.archived) }
    public func members(of projectId: String) -> [Member] { data.membersOf(projectId) }
    public func person(_ projectId: String, _ id: String?) -> Member? { data.person(projectId, id) }
    public func isShared(_ projectId: String) -> Bool { members(of: projectId).count > 1 }
    /** Open tasks that wait for this one. */
    private lazy var held = Dictionary(grouping: data.tasks.filter { $0.waitsFor != nil && !$0.isDone }, by: { $0.waitsFor! })
    public func waiting(for id: String) -> [Task] { held[id] ?? [] }
    public func comments(on id: String) -> [Comment] { data.comments[id] ?? [] }
    public func above(_ task: Task) -> [Task] { data.above(task) }

    /** With the inbox first. */
    public lazy var activeProjects = data.projects.filter { !$0.archived }.sorted { $0.isInbox == $1.isInbox ? $0.position < $1.position : $0.isInbox }
    private lazy var children = Dictionary(grouping: data.tasks.filter { $0.parentId != nil }.sorted(by: byPosition), by: { $0.parentId! })
    public func subtasks(of id: String) -> [Task] { children[id] ?? [] }

    private lazy var putAway = Set(data.sections.filter(\.archived).map(\.id))
    /** Whether it's in an archived section. */
    public func isPutAway(_ task: Task) -> Bool { task.sectionId.map(putAway.contains) ?? false }

    /** Open tasks outside of archived projects and sections. */
    public lazy var open: [Task] = {
        let archived = Set(data.projects.filter { $0.archived || $0.editing != nil }.map(\.id)).union(drafts)
        return data.tasks.filter { !$0.isDone && !archived.contains($0.projectId) && !isPutAway($0) }
    }()

    /** Whether a task is open in a project of others, so that it can't be seen. */
    private func isElsewhere(_ id: String?) -> Bool { id.map(data.waitsElsewhere.contains) ?? false }
    /** The open task that one waits for, if it can be seen. */
    public func blocker(of task: Task) -> Task? { self.task(task.waitsFor).flatMap { $0.isDone ? nil : $0 } }
    public func waitsElsewhere(_ task: Task) -> Bool { isElsewhere(task.waitsFor) }
    private func waits(_ task: Task) -> Bool { !task.isDone && ((task.waitUntil ?? "") > today || blocker(of: task) != nil || waitsElsewhere(task)) }
    private lazy var waitingIds: Set<String> = {
        guard data.tasks.contains(where: { $0.waitUntil != nil || $0.waitsFor != nil }) else { return [] }
        return Set(data.tasks.filter { task in
            var next: Task? = task
            for _ in 0..<maxLevels * 2 {
                guard let each = next else { return false }
                if waits(each) { return true }
                next = self.task(each.parentId)
            }
            return false
        }.map(\.id))
    }()

    /** Whether a task, or one that it is part of, has to wait for a day or for another task. */
    public func isWaiting(_ task: Task) -> Bool { waitingIds.contains(task.id) }
    /** With a reason of its own, so not because it's part of one. */
    public lazy var waitingTasks = open.filter { waits($0) }
    /** What can be done now. */
    public lazy var available = open.filter { !isWaiting($0) }

    public lazy var labels: [String] = Set(data.labels.map(\.name) + open.flatMap(\.labels)).sorted(by: isNaturallyBefore)
    /** Tells people apart by color, as a place in `projectColors`. Everyone keeps the same one as long as it's free, starting with who came first. */
    public func personColor(_ id: String) -> Int {
        var used = Set<Int>()
        /** The end of an ID is random, the start is a timestamp. */
        func usual(_ id: String) -> Int { (Int(id.suffix(4), radix: 16) ?? 0) % 10 }
        for person in Set(data.members.values.joined().map(\.id)).sorted() {
            var color = usual(person)
            if used.count == 10 { used = [] }
            while used.contains(color) { color = (color + 1) % 10 }
            if person == id { return color }
            used.insert(color)
        }
        return usual(id)
    }

    public func label(_ name: String) -> TaskLabel? { data.labels.first { $0.name == name } }

    private lazy var counts = Dictionary(grouping: available.filter { $0.parentId == nil }, by: \.projectId).mapValues(\.count)
    /** Open tasks that count for a project in the menu. */
    public func count(of projectId: String) -> Int { counts[projectId] ?? 0 }

    public func options(_ page: Page, _ project: Project? = nil) -> ViewOptions { page.complete(project == nil ? settings.view(page) : project?.view) }
    /** How a project looks, for who wants to see that. */
    public func look(of projectId: String?) -> Look? { settings.looks ? project(projectId)?.look : nil }
    public func sorted(_ tasks: [Task], _ view: ViewOptions) -> [Task] { tasks.sorted(by: view.sort.isBefore) }
    public func groups(_ tasks: [Task], _ view: ViewOptions, _ project: Project? = nil, all: Bool = false) -> [TaskGroup] {
        groupTasks(tasks.sorted(by: view.sort.isBefore), by: view.group, today: today, people: project.map { members(of: $0.id) } ?? [], projects: activeProjects, all: all)
    }

    /** Tasks for a page that can leave out those of others. Without anyone assigned it's for everyone. */
    public func forPage(_ page: Page, _ tasks: [Task]) -> [Task] { options(page).others ? tasks : tasks.filter { $0.assigneeId == nil || $0.assigneeId == me } }

    /** Such as “until Friday and until “Buy paint” is done”. Leaves out what is over. */
    public func describeWait(until: String?, for other: String?) -> String {
        let day = until.flatMap { $0 > today ? "until \(inText($0, today: today))" : nil }
        let task = task(other).flatMap { $0.isDone ? nil : "until “\($0.name)” is done" } ?? (isElsewhere(other) ? "until a task in another project is done" : nil)
        return [day, task].compactMap { $0 }.joined(separator: " and ")
    }

    public func describe(_ schedule: Schedule) -> String {
        guard let date = schedule.dueDate else { return "" }
        return [formatDate(date, today: today), schedule.dueTime.map { formatTime($0, hour12: hour12) }].compactMap { $0 }.joined(separator: " ")
    }

    /** What typed text can refer to. `own` is the task that it's about, and `refs` are what it has links to already. */
    public func context(projectId: String?, subtask: Bool = false, ignored: [Span] = [], own: Task? = nil, refs: [Task] = [], link: (@Sendable (Task) -> String)? = nil) -> QuickContext {
        let place = projectId ?? data.inbox?.id, open = open, all = data.tasks
        return QuickContext(
            today: today, now: localTime(), projects: subtask ? [] : activeProjects, sections: subtask ? [] : data.sections.filter { !$0.archived }, members: data.members,
            projectId: place, waiting: settings.uses(.waiting), flexible: settings.uses(.chores), ignored: ignored,
            tasks: {
                // Also those in a project that is archived, for what is in there too.
                let known = Set(open.map(\.id))
                return (open + all.filter { !$0.isDone && $0.projectId == place && !known.contains($0.id) }).filter { $0.id != own?.id }
            },
            refs: refs, link: link, canWait: { id in own.map { own in all.first { $0.id == id }.map(waitable(all, own)) ?? false } ?? true }
        )
    }

    /** Prepared once, as it takes long for thousands of tasks. */
    private lazy var texts = open.map { task in
        let name = fold(task.name)
        return (task: task, name: name, all: "\(name) \(fold(task.description)) \(task.labels.map { "@\(fold($0))" }.joined(separator: " "))")
    }

    /** Open tasks with all of these words, the best first. */
    public func search(_ query: String) -> [Task] {
        let words = fold(query).split(whereSeparator: \.isWhitespace).map(String.init)
        guard !words.isEmpty else { return [] }
        func has(_ text: String) -> Bool { words.allSatisfy { text.contains($0) } }
        let found = texts.compactMap { task, name, all -> (task: Task, rank: Int)? in
            guard has(all) else { return nil }
            return (task, !has(name) ? 2 : name.hasPrefix(words[0]) ? 0 : 1)
        }
        return found.sorted { $0.rank == $1.rank ? byDate($0.task, $1.task) : $0.rank < $1.rank }.map(\.task)
    }
}

private let deviceHour12 = DateFormatter.dateFormat(fromTemplate: "j", options: 0, locale: .current)?.contains("a") ?? false
