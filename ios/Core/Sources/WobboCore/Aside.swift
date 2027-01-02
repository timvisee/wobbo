// What widgets and the share sheet do. They run apart from the app, maybe at the same time, so they
// never touch its changes. They work on a copy, and leave an errand for the app when the server
// couldn't be reached. Doing one twice is fine.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

public struct Errand: Codable, Sendable, Identifiable, Equatable {
    public enum What: Codable, Sendable, Equatable {
        case add(Fields)
        /** With when it was due, as a repeating one moves on. */
        case complete(String, due: String?)
    }
    public let id: String
    let at: Int64
    public let what: What

    public init(_ what: What) { (id, at, self.what) = (newId(), now(), what) }
}

extension Storage {
    private var errandsFolder: URL { folder.appendingPathComponent("errands") }

    public func leave(_ errand: Errand) throws {
        try FileManager.default.createDirectory(at: errandsFolder, withIntermediateDirectories: true)
        try JSONEncoder().encode(errand).write(to: errandsFolder.appendingPathComponent("\(errand.id).json"), options: .atomic)
    }
    public func errands() -> [Errand] {
        let files = (try? FileManager.default.contentsOfDirectory(at: errandsFolder, includingPropertiesForKeys: nil)) ?? []
        return files.compactMap { file in (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(Errand.self, from: $0) } }.sorted { ($0.at, $0.id) < ($1.at, $1.id) }
    }
    public func finish(_ errand: Errand) { try? FileManager.default.removeItem(at: errandsFolder.appendingPathComponent("\(errand.id).json")) }

    private var asideFile: URL { folder.appendingPathComponent("aside.json") }

    /** What the app or a widget saw last. */
    func latest() -> Snapshot? {
        func changed(_ file: URL) -> Date { (try? FileManager.default.attributesOfItem(atPath: file.path)[.modificationDate] as? Date) ?? .distantPast }
        if changed(asideFile) > changed(folder.appendingPathComponent("state.json")), let data = try? Data(contentsOf: asideFile), let found = try? JSONDecoder().decode(Snapshot.self, from: data) { return found }
        return loadState()?.data
    }
    func saveAside(_ data: Snapshot) { try? JSONEncoder().encode(data).write(to: asideFile, options: .atomic) }
}

extension Space {
    public func perform(_ errand: Errand) {
        updateToday()
        switch errand.what {
        case .add(let input): if state.task(errand.id) == nil { addTask(input, id: errand.id, at: errand.at) }
        case .complete(let id, let due):
            let task = state.task(id)
            if let task, !task.isDone, task.recurrence == nil || task.occurrence == due { complete([task], told: nil, at: errand.at) }
            // The widget may know more than we do, so the server decides. It knows when this was done already.
            else if task == nil || due != nil, task?.isDone != true {
                change("POST", "/tasks/\(id)/complete", ["today": .string(localDate(ms: errand.at)), "due_date": JSON(due.map { String($0.prefix(10)) }), "at": .int(errand.at)], name: task?.content) { $0 }
            }
        }
    }
}

/** Nothing gets out. */
private struct Nowhere: Transport {
    func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) { throw URLError(.notConnectedToInternet) }
}

/**
 * The tasks of an account, without opening it. Also sends what was left before, and gets the latest
 * from the server when there is time. Nothing if it was never opened here.
 */
@MainActor public func lookIn(_ account: Account, _ main: Storage, userAgent: String, patience: TimeInterval = 8, transport: any Transport = Network()) async -> Overview? {
    guard account.session != nil, let data = main.latest() else { return nil }
    let copy = Storage(folder: FileManager.default.temporaryDirectory.appendingPathComponent("aside \(newId())"))
    defer { copy.clear() }
    if let origins = main.load("origins") { try? copy.save("origins", origins) }
    // What waits in the app goes first, as this may build on it. A damaged queue is for the app to deal with.
    let canSend = patience > 0 && (try? main.loadQueue())?.changes.isEmpty == true
    let space = Space(account, storage: copy, userAgent: userAgent, data: data, transport: canSend ? transport : Nowhere())
    let errands = main.errands()
    for errand in errands { space.perform(errand) }
    let here = space.state
    guard canSend else { await space.settle(); return here }

    var done = false
    Job {
        await space.synchronize()
        done = true
    }
    let end = Date().addingTimeInterval(patience)
    while !done, Date() < end { try? await Job.sleep(for: .milliseconds(50)) }
    let worked = done && space.connection.loaded && !space.hasChanges && space.account.session != nil
    if worked, space.problems.isEmpty { // Otherwise the app tells what went wrong.
        // Stored before the errands go, so that they never seem undone.
        main.saveAside(space.state.data)
        for errand in errands { main.finish(errand) }
    }
    await space.settle()
    return worked ? space.state : here
}

/** What is on a page, in the same order as there. */
public struct PageContent: Sendable {
    public struct Group: Sendable {
        public let title: String
        public let tasks: [Task]
        public init(title: String, tasks: [Task]) { (self.title, self.tasks) = (title, tasks) }
    }
    public let title: String
    public var tint: String?
    public let groups: [Group]
    public let empty: String
    public var showProject = true

    public init(title: String, tint: String? = nil, groups: [Group], empty: String, showProject: Bool = true) {
        (self.title, self.tint, self.groups, self.empty, self.showProject) = (title, tint, groups, empty, showProject)
    }

    public var count: Int { groups.reduce(0) { $0 + $1.tasks.count } }
}

/** By path, as on the website. Nothing when that page isn't there (anymore). */
@MainActor public func contentOf(_ state: Overview, page: String) -> PageContent? {
    func content(_ title: String, tint: String? = nil, _ groups: [(String, [Task])], _ empty: String, showProject: Bool = true) -> PageContent {
        PageContent(title: title, tint: tint, groups: groups.filter { !$0.1.isEmpty }.map { PageContent.Group(title: $0.0, tasks: $0.1) }, empty: empty, showProject: showProject)
    }
    func list(_ title: String, _ page: Page, _ tasks: [Task]) -> PageContent {
        let view = state.options(page)
        return content(title, state.groups(view.waiting ? tasks : tasks.filter { !state.isWaiting($0) }, view).map { ($0.title, $0.tasks) }, "Nothing here")
    }
    let today = state.today, parts = page.split(separator: "/").map { String($0).removingPercentEncoding ?? "" }
    switch parts.first {
    case "today", nil:
        let lists = TodayLists(state)
        return content("Today", [("", lists.overdue + lists.now + lists.good)], "Nothing left for today")
    case "upcoming":
        let view = state.options(.upcoming)
        let dated = state.sorted(state.forPage(.upcoming, view.waiting ? state.open : state.available).filter { $0.dueDate != nil }, view)
        let days = Dictionary(grouping: dated.filter { !isOverdue($0, today: today) }) { max($0.dueDate!, today) }
        return content("Upcoming", [("Overdue", dated.filter { isOverdue($0, today: today) })] + days.sorted { $0.key < $1.key }.map { (formatDate($0.key, today: today), $0.value) }, "Nothing is planned")
    case "assigned": return list("Assigned to me", .assigned, state.open.filter { $0.assigneeId == state.me })
    case "label":
        guard let name = parts.last, state.labels.contains(name) else { return nil }
        return list("@\(name)", .label, state.open.filter { $0.labels.contains(name) })
    default:
        guard let project = state.activeProjects.first(where: { parts == ["inbox"] ? $0.isInbox : parts == ["project", $0.id] }) else { return nil }
        let view = state.options(.project, project)
        let tasks = state.sorted(state.open.filter { $0.projectId == project.id && $0.parentId == nil && (view.waiting || !state.isWaiting($0)) }, view)
        let sections = state.sections(of: project.id)
        let groups = view.group == .section
            ? [("", tasks.filter { task in !sections.contains { $0.id == task.sectionId } })] + sections.map { section in (section.name, tasks.filter { $0.sectionId == section.id }) }
            : state.groups(tasks, view, project).map { ($0.title, $0.tasks) }
        let look = state.look(of: project.id)
        return content([look?.emoji, project.name].compactMap { $0 }.joined(separator: " "), tint: look?.tint, groups, "Nothing left to do", showProject: false)
    }
}

/** More at once is too much. */
public let mostLines = 500

/** When a text from another app is a list, without bullets, numbers and checkboxes. A title with a link isn't. */
public func linesIn(_ text: String) -> [String] {
    let lines = text.split(whereSeparator: \.isNewline).map { line in
        line.replacingOccurrences(of: #"^\s*(?:(?:[-*•]|\d+[.)])\s+)?(?:\[[ xX]?\]\s+)?"#, with: "", options: .regularExpression).trimmingCharacters(in: .whitespaces)
    }.filter { !$0.isEmpty }
    return lines.count > 1 && !lines.contains { $0.range(of: #"^https?://\S+$"#, options: [.regularExpression, .caseInsensitive]) != nil } ? lines : []
}
