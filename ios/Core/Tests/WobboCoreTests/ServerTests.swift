// With a real server that has the examples of `wobbo demo`, see docs/ios.md.

import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import WobboCore

private let server = ProcessInfo.processInfo.environment["WOBBO_TEST_SERVER"]
private let agent = "Wobbo/test (iOS 27; iPhone)"

@Suite(.enabled(if: server != nil)) struct ServerTests {
    /** What the browser does when someone signs in and allows the app. */
    private func allow(_ attempt: Attempt) async throws -> String {
        let browser = Api(server: attempt.server, session: nil, userAgent: agent)
        let login = try await browser.send("POST", "/auth/login", .object(["email": "robin@example.com", "password": "plenty of examples"]))
        let session = try #require(Api.sessionCookie(login.cookies))
        let answer = try await Api(server: attempt.server, session: session, userAgent: agent).send("POST", "/auth/app", .object(["challenge": .string(attempt.challenge)]))
        return try #require(JSONDecoder().decode(Fields.self, from: answer.body)["code"]?.text)
    }

    /** Everything that was predicted has to be what the server makes of it. */
    @MainActor @Test func signInAndChangeThings() async throws {
        let (address, info) = try await findServer(server!, userAgent: agent)
        #expect(info.app)
        let attempt = Attempt(server: address)
        let code = try await allow(attempt)
        let back = URL(string: "\(callbackScheme)://signed-in?code=\(code)&state=\(attempt.state)")!
        let (account, data) = try await Api.signIn(attempt, code: #require(attempt.code(from: back)), userAgent: agent)
        #expect(account.email == "robin@example.com")
        // The code only works once.
        await #expect(throws: ApiError.self) { try await Api.signIn(attempt, code: code, userAgent: agent) }

        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let space = Space(account, storage: Storage(folder: folder), userAgent: agent, data: data)
        func check(_ what: String, _ ids: [String]) async {
            let predicted = ids.map { space.state.task($0) }
            await space.synchronize()
            #expect(space.problems.isEmpty && !space.hasChanges, "\(what)")
            for (id, before) in zip(ids, predicted) {
                // What is done isn't part of what the server sends, and it numbers things by itself.
                var (before, after) = (before.flatMap { $0.isDone ? nil : $0 }, space.state.task(id).flatMap { $0.isDone ? nil : $0 })
                for each in [\Task.createdAt] { before?[keyPath: each] = 0; after?[keyPath: each] = 0 }
                before?.position = 0; after?.position = 0
                before?.lastDoneAt = nil; after?.lastDoneAt = nil
                #expect(before == after, "\(what)")
            }
        }
        let project = space.addProject(name: "From the app", color: "teal")
        space.addSection(to: project, name: "First")
        let section = try #require(space.state.sections(of: project).first)
        let text = parse("Water plants every 3 days at 9:00 @garden p2", space.state.context(projectId: project))
        let task = space.addTask(text.fields + ["project_id": .string(project), "section_id": .string(section.id)])
        let sub = space.addTask(["content": "Fill the can", "parent_id": .string(task)])
        await check("adding", [task, sub])
        space.complete(space.state.task(sub)!)
        space.complete(space.state.task(task)!)
        #expect(space.state.task(task)?.dueDate == addDays(localDate(), 3))
        await check("completing", [task, sub])
        space.message?.undo?()
        #expect(space.state.task(task)?.dueDate == localDate())
        await check("undoing", [task])
        space.update(space.state.task(task)!, ["content": "Water all plants", "description": "Not too much"])
        space.addComment(space.state.task(task)!, "They look happy")
        space.move(space.state.task(task)!, to: space.state.data.inbox!.id, section: nil)
        await check("moving", [task])
        #expect(space.state.comments(on: task).map(\.content) == ["They look happy"])
        space.delete([space.state.task(task)!])
        await check("deleting", [task])
        space.message?.undo?()
        await check("restoring", [task])
        space.changeView(.today, ViewOptions(sort: .name, group: .none))
        space.update(space.state.project(project)!, ["name": "Renamed", "favorite": true])
        await space.synchronize()
        #expect(space.state.options(.today).sort == .name)
        #expect(space.state.project(project)?.favorite == true)
        space.changeView(.today, Page.today.usual)
        space.delete(space.state.project(project)!)
        space.delete([space.state.task(task)!])
        await space.synchronize()
        #expect(space.state.project(project) == nil && space.problems.isEmpty)

        let api = space.api
        await space.signOut()
        #expect(!FileManager.default.fileExists(atPath: folder.path))
        await #expect(throws: ApiError.self) { try await api.snapshot() }
    }

    @Test func noServer() async {
        await #expect(throws: ApiError("There is no Wobbo server at this address, or it can’t be reached")) { try await findServer("http://127.0.0.1:1", userAgent: agent) }
    }
}
