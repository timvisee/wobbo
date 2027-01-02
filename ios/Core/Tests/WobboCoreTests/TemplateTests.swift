import Foundation
import Testing
@testable import WobboCore

private let today = "2026-01-07" // A Wednesday.

@Test func templates() throws {
    let tasks = [
        todo("a", ["due_date": "2026-01-30", "section_id": "s", "labels": .array(["x"])]), todo("b", ["parent_id": "a", "priority": 1]), todo("c", ["waits_for": "a", "wait_until": "2026-01-31"]),
    ]
    let data = snapshot(Project(id: "own", name: "Trip", color: "blue"), [ProjectSection(id: "s", projectId: "own", name: "First")], tasks, day: "2026-02-01")
    var first = TemplateTask("a", day: -2, section: 0)
    first.labels = ["x"]
    #expect(data.tasks[0] == first && data.tasks[1].parent == 0 && data.tasks[2].after == 0 && data.color == "blue")
    // What is usual is left out.
    let sent = try JSONDecoder().decode(JSON.self, from: JSONEncoder().encode(data))
    #expect(sent.fields?["tasks"]?.items?[0] == ["content": "a", "day": -2, "section": 0, "labels": .array(["x"])])
    #expect(try JSONDecoder().decode(TemplateData.self, from: JSONEncoder().encode(data)) == data)
    var id = 0
    let inputs = expand(data, on: "2026-03-01", projectId: "p", sections: ["new"], people: []) { id += 1; return "id\(id)" }
    #expect(inputs[0]["due_date"]?.text == "2026-02-27" && inputs[0]["section_id"]?.text == "new")
    #expect(inputs[1]["parent_id"]?.text == "id1" && inputs[2]["waits_for"]?.text == "id1" && inputs[2]["wait_until"]?.text == "2026-02-28")
    #expect(fit("FREQ=WEEKLY;BYDAY=MO", today) == "2026-01-12" && fit("FREQ=MONTHLY;BYMONTHDAY=-1", today) == "2026-01-31" && fit("FREQ=MONTHLY;BYDAY=2TU", today) == "2026-01-13")
    #expect(describeDays(-14) == "2 weeks before" && describeDays(1) == "1 day after" && describe(exampleTemplates[0].data) == "18 tasks, 4 sections")
    #expect(firstDay(exampleTemplates[0].data, today: today) == "2026-01-21")
}

@MainActor private func space() throws -> (Space, URL) {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(newId())
    let snapshot: JSON = [
        "user": ["id": "me", "name": "Me", "email": "", "settings": [:]],
        "projects": .array([["id": "in", "name": "Inbox", "owner_id": "me", "is_inbox": true], ["id": "own", "name": "Home", "owner_id": "me"]]),
        "sections": .array([["id": "s", "project_id": "own", "name": "Kitchen"]]),
        "members": ["own": .array([["id": "me", "name": "Me"], ["id": "ann", "name": "Ann"], ["id": "ben", "name": "Ben"]])],
        "labels": .array([["name": "x", "color": "red"], ["name": "y", "color": "blue"]]),
        "tasks": .array([
            ["id": "dishes", "project_id": "own", "content": "Dishes", "position": 1, "created_at": 0, "labels": .array(["x"]), "recurrence": "FREQ=DAILY", "due_date": "2026-01-01", "assignee_id": "ann", "turns": .array(["ann", "ben", "me"])],
            ["id": "b", "project_id": "own", "section_id": "s", "content": "B", "position": 2, "created_at": 0, "labels": .array(["x", "y"])], ["id": "c", "project_id": "own", "section_id": "s", "content": "C", "position": 3, "created_at": 0],
        ]),
    ]
    let data = try JSONDecoder().decode(Snapshot.self, from: JSONEncoder().encode(snapshot))
    return (Space(Account(server: "http://127.0.0.1:1", userId: "me", name: "Me", email: "", session: nil), storage: Storage(folder: folder), userAgent: "test", data: data), folder)
}

/** Changing a template through a project, which shouldn't change anything by itself. */
@MainActor @Test func editingATemplate() throws {
    let (space, folder) = try space()
    defer { try? FileManager.default.removeItem(at: folder) }
    #expect(space.saveTemplate("Cleaning", exampleTemplates[2].data))
    let template = space.state.data.templates[0], open = space.state.open.count
    let id = space.editTemplate(template)
    #expect(space.editTemplate(template) == id && space.edited(in: id)?.name == "Cleaning")
    // It's not something to do.
    #expect(space.state.data.tasks.count { $0.projectId == id } == 7 && space.state.open.count == open)
    // Also on another device, which only has what the server knows.
    let known = try JSONDecoder().decode(Project.self, from: JSONEncoder().encode(space.state.project(id)!))
    #expect(known.editing?.given == space.origins[id]?.given && known.editing?.template == template.id)
    space.setOrigin(id, nil)
    #expect(space.editTemplate(template) == id && space.state.open.count == open)
    // Until someone keeps the project on another device, once the server knows about it.
    space.setOrigin(id, Origin(template: template.id, day: today, editing: true))
    var kept = space.state.data
    for i in kept.projects.indices { kept.projects[i].editing = nil }
    space.followOrigins(kept)
    #expect(space.origin(of: id)?.editing == true)
    space.followOrigins(space.state.data)
    space.followOrigins(kept)
    #expect(space.origin(of: id)?.editing == false)
    space.setOrigin(id, nil)
    #expect(space.saveEdited(space.state.project(id)!)?.data == template.data)
    #expect(space.state.project(id) == nil && space.origins.isEmpty && space.state.data.templates == [template])

    let used = space.useTemplate(template, on: today, projectId: "own")
    #expect(used == "own" && space.state.sections(of: "own").map(\.name) == ["Kitchen", "Every week", "Now and then"] && space.state.open.count == open + 7)
    space.message?.undo?()
    #expect(space.state.sections(of: "own").count == 1 && space.state.open.count == open)
}

@MainActor @Test func peopleAndLabels() throws {
    let (space, folder) = try space()
    defer { try? FileManager.default.removeItem(at: folder) }
    let project = space.state.project("own")!
    space.skipTurn(space.state.task("dishes")!)
    #expect(space.state.task("dishes")?.assigneeId == "ben")
    space.removeMember(project, "ben")
    #expect(space.state.task("dishes")?.assigneeId == "me" && space.state.task("dishes")?.turns == ["ann", "me"])
    space.setTurns(space.state.task("b")!, ["ann", "me"], repeating: "FREQ=WEEKLY")
    #expect(space.state.task("b")?.assigneeId == "ann" && space.state.task("b")?.recurrence == "FREQ=WEEKLY" && turnsOf(space.state.task("b")!, members: space.state.members(of: "own")).count == 2)

    space.saveLabel("y", color: "red", favorite: false, previous: "x")
    #expect(space.state.task("b")?.labels == ["y"] && space.state.label("y")?.color == "blue" && space.state.label("x") == nil)
    space.deleteLabel("y")
    #expect(space.state.labels.isEmpty && cleanLabel(" @to do ") == "to-do")
    #expect(Can.presets[1].can.text == "See, add and check off tasks" && Can(add: true).isSame(Can.presets[2].can))

    let column = ["b", "c"].map { space.state.task($0)! }
    space.place("dishes", ["section_id": "s"], before: "c", in: column, sorted: true)
    #expect(space.state.task("dishes")?.sectionId == "s" && space.state.data.tasks.filter { $0.sectionId == "s" }.sorted(by: byPosition).map(\.id) == ["b", "dishes", "c"])
    space.removeMember(project, "me")
    #expect(space.state.project("own") == nil)
}

@Test func linksInATemplateGoToTheNewTasks() {
    func link(_ id: String) -> String { "[x](https://a.example/today?task=\(id))" }
    var (first, second) = (Task(id: "a", projectId: "own", content: "Do \(link("b"))"), Task(id: "b", projectId: "own", content: "B"))
    (first.description, first.position, second.position) = ("\(link("b")) é \(link("z"))", 1, 2)
    let data = snapshot(Project(id: "own", name: "Trip", color: "blue"), [], [first, second], day: "2026-01-01")
    #expect(data.tasks.map(\.was) == [nil, "b"])
    var id = 0
    let made = expand(data, on: "2026-01-01", projectId: "p", sections: [], people: []) { id += 1; return "id\(id)" }
    #expect(made[0]["content"]?.text == "Do \(link("id2"))")
    #expect(made[0]["description"]?.text == "\(link("id2")) é \(link("z"))")
}
