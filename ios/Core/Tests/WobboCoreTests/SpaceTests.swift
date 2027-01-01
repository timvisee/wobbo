// Keeping things in sync, with a server that can be away or refuse things.

import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import WobboCore

private final class FakeServer: Transport, @unchecked Sendable {
    private let lock = NSLock()
    private var refusals: [String: (Int, String)] = [:]
    private var down = false
    private var names = ["Milk"]
    private(set) var received: [(what: String, body: Fields, cookie: String?)] = []
    private var version = 1

    func refuse(_ what: String, _ status: Int? = nil, _ reason: String = "") { lock.withLock { refusals[what] = status.map { ($0, reason) } } }
    func setDown(_ value: Bool) { lock.withLock { down = value } }
    var changes: [(what: String, body: Fields, cookie: String?)] { lock.withLock { received.filter { !$0.what.hasPrefix("GET") } } }

    func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        await Job.yield()
        return try lock.withLock {
            if down { throw URLError(.cannotConnectToHost) }
            let what = "\(request.httpMethod!) \(request.url!.path.dropFirst(4))"
            let body = request.httpBody.flatMap { try? JSONDecoder().decode(Fields.self, from: $0) } ?? [:]
            received.append((what, body, request.value(forHTTPHeaderField: "Cookie")))
            func answer(_ status: Int, _ text: String) -> (Data, HTTPURLResponse) {
                (Data(text.utf8), HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: ["x-wobbo": "1", "ETag": "v\(version)"])!)
            }
            if let (status, reason) = refusals[what] { return answer(status, #"{"error":"\#(reason)"}"#) }
            if what == "POST /tasks", let name = body["content"]?.text {
                names.append(name)
                version += 1
            }
            guard what == "GET /state" else { return answer(200, "{}") }
            if request.value(forHTTPHeaderField: "If-None-Match") == "v\(version)" { return answer(304, "") }
            let tasks = names.map { #"{"id":"\#($0.lowercased())","project_id":"inbox","content":"\#($0)"}"# }.joined(separator: ",")
            return answer(200, #"{"user":{"id":"u","name":"Robin","email":"r@example.com"},"projects":[{"id":"inbox","name":"Inbox","is_inbox":true}],"tasks":[\#(tasks)]}"#)
        }
    }
}

@MainActor private final class Device {
    let server = FakeServer()
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    var storage: Storage { Storage(folder: folder) }
    let account = Account(server: "http://example.com", userId: "u", name: "Robin", email: "r@example.com", session: "secret")
    func open(_ data: Snapshot? = nil, session: String? = "secret") -> Space {
        var account = account
        account.session = session
        return Space(account, storage: storage, userAgent: "test", data: data, transport: server)
    }
    deinit { try? FileManager.default.removeItem(at: folder) }
}

@MainActor private func names(_ space: Space) -> [String] { space.state.data.tasks.map(\.content).sorted() }

@MainActor @Suite struct SpaceTests {
    private let device = Device()
    private var server: FakeServer { device.server }

    @Test func worksWithoutConnection() async throws {
        let space = device.open()
        await space.synchronize()
        await space.settle()
        server.setDown(true)
        space.addTask(["content": "Bread"])
        await space.synchronize()
        #expect(!space.connection.online && space.connection.waiting == 1)
        #expect(names(space) == ["Bread", "Milk"])
        await space.settle()

        // Also after closing it.
        let later = device.open()
        #expect(names(later) == ["Bread", "Milk"] && later.connection.waiting == 1)
        server.setDown(false)
        await later.synchronize()
        #expect(later.connection.online && later.connection.waiting == 0)
        #expect(server.changes.map(\.what) == ["POST /tasks"])
        #expect(try device.storage.loadQueue().changes.isEmpty)
    }

    @Test func closedBeforeTheStateIsStored() async {
        let space = device.open()
        await space.synchronize()
        await space.settle()
        server.setDown(true)
        space.addTask(["content": "Bread"])
        space.complete(space.state.task("milk")!)
        // Nothing waited for storing what these did, only the changes themselves are there.
        let later = device.open()
        #expect(names(later) == ["Bread", "Milk"])
        #expect(later.state.task("milk")?.isDone == true)
    }

    @Test func refusedChangesAreTold() async {
        let space = device.open()
        await space.synchronize()
        server.refuse("PATCH /tasks/milk", 400, "That name is too long")
        space.update(space.state.task("milk")!, ["content": "Oat milk"])
        space.addTask(["content": "Bread"])
        await space.synchronize()
        #expect(space.problems.count == 1 && space.problems[0].text.contains("That name is too long") && space.problems[0].content == "Oat milk")
        // The rest goes on, and the server is right about the name.
        #expect(names(space) == ["Bread", "Milk"])
        #expect(device.open().problems.count == 1)
        space.dismiss(space.problems[0])
        #expect(device.open().problems.isEmpty)
    }

    @Test func nothingDisappearsWhileOthersAreSent() async {
        let space = device.open()
        await space.synchronize()
        for i in 0..<60 {
            space.addTask(["content": .string("Task \(i)")])
            #expect(space.state.data.tasks.contains { $0.content == "Task \(i)" })
            // All at different moments of sending the ones before.
            for _ in 0..<i % 7 { await Job.yield() }
            #expect(space.state.data.tasks.count == i + 2)
        }
        await space.synchronize()
        #expect(server.changes.map { $0.body["content"]?.text } == (0..<60).map { "Task \($0)" })
    }

    @Test func aFailingServerGetsItAgain() async {
        let space = device.open()
        await space.synchronize()
        server.refuse("POST /tasks", 500, "Something went wrong")
        space.addTask(["content": "Bread"])
        await space.synchronize()
        #expect(space.connection.stuck?.name == "Bread" && space.connection.waiting == 1)
        server.refuse("POST /tasks")
        await space.synchronize()
        #expect(space.connection.stuck == nil && space.connection.waiting == 0 && space.problems.isEmpty)

        server.refuse("POST /tasks", 500)
        space.addTask(["content": "Jam"])
        await space.synchronize()
        await space.skipStuck()
        #expect(space.connection.waiting == 0 && space.problems.map(\.content) == ["Jam"])
    }

    @Test func aTaskWithoutItsSectionStillArrives() async {
        let space = device.open()
        await space.synchronize()
        server.refuse("POST /tasks", 404, "Not found")
        space.addTask(["content": "Bread", "section_id": "gone"])
        await space.synchronize()
        let attempts = server.changes.map(\.body)
        #expect(attempts.count == 3 && attempts[0]["section_id"] == "gone" && attempts[1]["section_id"] == nil && attempts[2]["project_id"] == nil)
        #expect(space.problems.count == 1)
    }

    @Test func somethingThatIsGoneIsNoProblem() async {
        let space = device.open()
        await space.synchronize()
        server.refuse("GET /tasks/gone", 404, "Not found")
        let task: Task? = await space.load("/tasks/gone")
        #expect(task == nil && space.message == nil)
        server.refuse("GET /tasks/gone", 500, "Broken")
        let again: Task? = await space.load("/tasks/gone")
        #expect(again == nil && space.message?.text == "Broken")
    }

    @Test func changesWaitForSigningInAgain() async throws {
        let space = device.open()
        await space.synchronize()
        var ended = 0
        space.onSignedOut = { ended += 1 }
        server.refuse("POST /tasks", 401, "Please sign in")
        space.addTask(["content": "Bread"])
        await space.synchronize()
        await space.settle()
        // Nothing to see for who doesn't sign in.
        #expect(ended == 1 && space.isEmpty && space.account.session == nil)
        #expect(device.storage.loadState() == nil)
        server.refuse("POST /tasks")
        let data = try await Api(server: "http://example.com", session: "new", userAgent: "test", transport: server).snapshot()
        let again = device.open(data, session: "new")
        #expect(names(again) == ["Bread", "Milk"])
        await again.synchronize()
        #expect(server.changes.last?.what == "POST /tasks" && server.changes.last?.cookie == "session=new")
        #expect(again.connection.waiting == 0)
    }

    @Test func aFullDeviceKeepsGoing() async throws {
        let space = device.open()
        await space.synchronize()
        await space.settle()
        server.setDown(true)
        // A file where the folder should be, so that nothing can be stored.
        try FileManager.default.removeItem(at: device.folder)
        try Data().write(to: device.folder)
        space.addTask(["content": "Bread"])
        #expect(space.message?.text.contains("full") == true && names(space) == ["Bread", "Milk"])
        server.setDown(false)
        await space.synchronize()
        #expect(server.changes.count == 1 && space.connection.waiting == 0)
    }

    @Test func undoing() async {
        let space = device.open()
        await space.synchronize()
        space.delete([space.state.task("milk")!])
        #expect(names(space) == [] && space.gone == ["milk"])
        space.message?.undo?()
        #expect(names(space) == ["Milk"] && space.gone == [])
        await space.synchronize()
        #expect(server.changes.map(\.what) == ["DELETE /tasks/milk", "POST /tasks/milk/restore"])
    }

    /** What widgets do, next to an app that may be open. */
    @Test func worksAside() async throws {
        let space = device.open(), account = device.account, storage = device.storage
        func look(_ patience: TimeInterval = 5) async -> [String]? { await lookIn(account, storage, userAgent: "test", patience: patience, transport: server)?.open.map(\.content).sorted() }
        #expect(await look() == nil)
        await space.synchronize()
        await space.settle()
        #expect(await look(0) == ["Milk"])

        // Without a connection it's left for the app.
        server.setDown(true)
        let bread = Errand(.add(["content": "Bread"]))
        try storage.leave(bread)
        try storage.leave(Errand(.complete("milk", due: nil)))
        #expect(await look() == ["Bread"])
        #expect(storage.errands().count == 2 && server.changes.isEmpty)
        for errand in storage.errands() {
            space.perform(errand)
            storage.finish(errand)
        }
        #expect(names(space).contains("Bread") && space.state.open.map(\.content) == ["Bread"])
        space.perform(bread)
        #expect(names(space).filter { $0 == "Bread" }.count == 1)

        // Those of the app go first.
        server.setDown(false)
        try storage.leave(Errand(.add(["content": "Eggs"])))
        let before = server.changes.count
        #expect(await look()?.contains("Eggs") == true && storage.errands().count == 1)
        await space.synchronize()
        await space.settle()
        #expect(server.changes.count >= before && !space.hasChanges)
        #expect(await look()?.contains("Eggs") == true && storage.errands().isEmpty)
        #expect(server.changes.filter { $0.body["content"]?.text == "Eggs" }.count == 1)
        // Also when asked again without a connection.
        #expect(await look(0)?.contains("Eggs") == true)

        // The app tells what the server refuses.
        server.refuse("POST /tasks", 400, "no")
        try storage.leave(Errand(.add(["content": "Tea"])))
        _ = await look()
        #expect(storage.errands().count == 1)
    }

    @Test func signsInAgain() async throws {
        let space = device.open()
        await space.synchronize()
        let data = space.state.data
        server.setDown(true)
        space.addTask(["content": "Bread"])
        var account = device.account
        account.session = "other"
        space.signedIn(account, data)
        #expect(names(space) == ["Bread", "Milk"])
        server.setDown(false)
        await space.synchronize()
        #expect(server.changes.last?.cookie?.contains("other") == true && !space.hasChanges)
    }
}

@MainActor @Test func pagesOfWidgets() {
    func task(_ id: String, _ set: (inout Task) -> Void) -> Task {
        var task = Task(id: id, projectId: "p", content: id)
        set(&task)
        return task
    }
    var data = Snapshot()
    data.projects = [Project(id: "p", name: "Home", color: "blue")]
    data.sections = [ProjectSection(id: "s", projectId: "p", name: "Kitchen")]
    data.tasks = [task("late") { $0.dueDate = "2026-01-05" }, task("now") { $0.dueDate = "2026-01-07"; $0.sectionId = "s" }, task("next") { $0.dueDate = "2026-01-08"; $0.labels = ["a b"] }, task("some") { _ in }]
    let state = Overview(data, today: "2026-01-07")
    func groups(_ page: String) -> [String]? { contentOf(state, page: page)?.groups.map { "\($0.title): \($0.tasks.map(\.id).joined(separator: " "))" } }
    #expect(groups("/today") == [": late now"])
    #expect(groups("/upcoming") == ["Overdue: late", "Today: now", "Tomorrow: next"])
    #expect(groups("/project/p") == [": late next some", "Kitchen: now"])
    #expect(groups("/label/a%20b") == [": next"])
    #expect(groups("/project/x") == nil && groups("/label/x") == nil)
}

@Test func links() throws {
    let link = try #require(PageLink(URL(string: "com.timvisee.wobbo:/open?server=https%3A%2F%2Ftodo.example.com&page=%2Flabel%2Fa%2520b&user=anna")!))
    #expect(link == PageLink(server: "https://todo.example.com", page: "/label/a%20b", user: "anna") && PageLink(link.url) == link)
    #expect(PageLink(URL(string: "com.timvisee.wobbo:/open?server=javascript:x&page=/")!) == nil && PageLink(URL(string: "com.timvisee.wobbo:/other?server=https://a.nl")!) == nil)
    func account(_ server: String, _ user: String) -> Account { Account(server: server, userId: user, name: "", email: "", session: nil) }
    let all = [account("https://other.nl", "anna"), account("http://todo.example.com", "ben"), account("https://TODO.example.com:443", "anna")]
    #expect(link.account(in: all, current: nil) == all[2])
    #expect(PageLink(server: link.server, page: "/").account(in: all, current: nil) == all[1] && PageLink(server: link.server, page: "/").account(in: all, current: all[2].key) == all[2])
    #expect(PageLink(server: link.server, page: "/", user: "carl").account(in: all, current: nil) == nil)
}

@Test func sharedLists() {
    #expect(linesIn("- [ ] Milk\n2. Bread\n\n• Eggs") == ["Milk", "Bread", "Eggs"])
    #expect(linesIn("A title\nhttps://example.com/x").isEmpty && linesIn("Just one").isEmpty)
}

@MainActor @Test func severalAtOnce() async {
    var data = Snapshot()
    data.user = User(id: "u")
    data.projects = [Project(id: "p", name: "Home", color: "blue"), Project(id: "q", name: "Work", color: "blue")]
    func task(_ id: String, _ set: (inout Task) -> Void = { _ in }) -> Task {
        var task = Task(id: id, projectId: "p", content: id)
        set(&task)
        return task
    }
    let today = localDate()
    data.tasks = [task("a") { $0.labels = ["x"] }, task("sub") { $0.parentId = "a" }, task("sub2") { ($0.parentId, $0.waitsFor) = ("a", "sub") }, task("b") { ($0.dueDate, $0.recurrence) = (today, "FREQ=DAILY") }, task("c") { $0.waitsFor = "b" }]
    let device = Device()
    device.server.setDown(true)
    let space = device.open(data)
    func all(_ ids: String...) -> [Task] { ids.compactMap { space.state.task($0) } }

    #expect(space.waitCandidates(for: all("b")[0]).contains(all("a")[0]) && !space.waitCandidates(for: all("b")[0]).contains(all("c")[0]) && !space.waitCandidates(for: all("a")[0]).contains(all("sub")[0]))
    let undo = space.complete(all("a", "sub", "b"))
    #expect(space.message?.text == "2 tasks completed, “c” is up next" && all("a", "sub", "sub2").allSatisfy(\.isDone) && all("b")[0].dueDate == addDays(today, 1))
    undo?()
    #expect(!all("a", "sub", "sub2").contains { $0.isDone } && all("b")[0].dueDate == today && all("c")[0].waitsFor == "b")

    space.completeForever(all("b")[0])
    #expect(all("b")[0].isDone && space.message?.text.hasPrefix("Completed for good") == true)
    space.message?.undo?()
    #expect(!all("b")[0].isDone && all("b")[0].recurrence == "FREQ=DAILY")

    let copy = space.duplicate(all("a")[0]), below = space.state.subtasks(of: copy)
    #expect(below.map(\.content) == ["sub", "sub2"] && below[1].waitsFor == below[0].id && space.state.task(copy)?.labels == ["x"])

    let added = space.addTasks([["content": "x", "project_id": "p"], ["content": "y", "project_id": "p"]])
    space.placeBefore(added, "c")
    let order = space.state.sorted(space.state.open.filter { $0.parentId == nil && $0.projectId == "p" }, ViewOptions(sort: .manual, group: .none)).map(\.content)
    #expect(Array(order.drop { $0 != "x" }.prefix(3)) == ["x", "y", "c"])

    space.changeLabels(all("a", "c"), add: ["y"], remove: ["x"])
    #expect(all("a")[0].labels == ["y"] && all("c")[0].labels == ["y"])
    space.move(all("a", "sub", "c"), to: "q", section: nil)
    #expect(all("a", "sub", "c").allSatisfy { $0.projectId == "q" } && all("sub")[0].parentId == "a")
}
