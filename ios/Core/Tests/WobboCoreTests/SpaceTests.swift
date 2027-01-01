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
}
