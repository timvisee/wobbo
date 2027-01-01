import Foundation
import Testing
@testable import WobboCore

private let today = "2026-01-07" // A Wednesday.

private func html(_ parts: [Inline]) -> String {
    parts.map { part in
        switch part {
        case .text(let text): text
        case .code(let text): "<code>\(text)</code>"
        case .bold(let inside): "<b>\(html(inside))</b>"
        case .italic(let inside): "<i>\(html(inside))</i>"
        case .struck(let inside): "<s>\(html(inside))</s>"
        case .link(let url, let inside): "<a \(url)>\(inside.map(html) ?? url)</a>"
        }
    }.joined()
}

/** The same cases as the other apps. */
@Test func markdown() throws {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../tests/markdown.json")
    let cases = try JSONDecoder().decode([[String]].self, from: Data(contentsOf: file))
    #expect(cases.count > 20)
    for each in cases {
        let shown = blocksOf(each[0]).map { block in
            switch block {
            case .text(let text): html(inlineOf(text))
            case .quote(let text): "<quote>\(html(inlineOf(text)))</quote>"
            case .code(let text): "<pre>\(text)</pre>"
            case .heading(let text, let level): "<h\(level)>\(html(inlineOf(text)))</h\(level)>"
            case .rule: "<hr>"
            case .item(let text, _, _, _, _): "<li>\(html(inlineOf(text)))</li>"
            }
        }.joined()
        #expect(shown == each[1], "\(each[0])")
    }
}

@Test func writing() {
    #expect(toggleBox("a\n- [ ] b\n- [x] c", line: 1) == "a\n- [x] b\n- [x] c" && toggleBox("- [X] c", line: 0) == "- [ ] c" && toggleBox("a", line: 3) == "a")
    #expect(blocksOf("  1. [x] a") == [.item("a", marker: "1.", depth: 1, line: 0, done: true)])
    #expect(continueList("a\n- [x] b").map { "\($0.remove) \($0.insert)" } == "0 \n- [ ] " && continueList("9. a")?.insert == "\n10. ")
    #expect(continueList("- a\n- ")?.remove == 2 && continueList("no list") == nil)
    #expect(plainOf("**a** [b](https://x.nl) `c`") == "a b c")
    // Takes no time, however it's written.
    let start = Date()
    for text in [String(repeating: "*", count: 20_000), String(repeating: "a *b ", count: 4000), String(repeating: "[", count: 20_000)] { _ = inlineOf(text) }
    #expect(Date().timeIntervalSince(start) < 20)
}

@MainActor @Test func suggestsNames() {
    var data = Snapshot()
    data.projects = [Project(id: "a", name: "Groceries", color: "blue"), Project(id: "b", name: "Café garden", color: "blue")]
    data.sections = [ProjectSection(id: "s", projectId: "a", name: "Fruit")]
    var task = Task(id: "t", projectId: "a", content: "t")
    task.labels = ["errand", "phone"]
    data.tasks = [task]
    let state = Overview(data, today: today)
    func names(_ text: String, subtask: Bool = false) -> [String] { state.suggestions(for: text, parse(text, state.context(projectId: "a")), projectId: "a", subtask: subtask).all.map { String($0.label.dropFirst()) } }
    #expect(names("Milk #g") == ["Groceries", "Café garden"] && names("Milk #cafe") == ["Café garden"] && names("#g", subtask: true).isEmpty)
    #expect(names("x @") == ["errand", "phone"] && names("x @phone").isEmpty && names("x /fr") == ["Fruit"])
    #expect(names("mail a@b").isEmpty && names("Milk #g ").isEmpty)
}

@MainActor @Test func activity() throws {
    func entry(_ id: Int, _ kind: String, _ changes: JSON = [:], minute: Int = 0) throws -> Entry {
        let fields: JSON = ["id": .string("\(id)"), "project_id": "p", "task_id": .string("t\(id)"), "user": ["id": "me", "name": "Robin"], "at": .int(Int64(10_000_000 - minute * 60_000)), "kind": .string(kind), "content": "Milk", "changes": changes]
        return try JSONDecoder().decode(Entry.self, from: JSONEncoder().encode(fields))
    }
    var data = Snapshot()
    data.user = try JSONDecoder().decode(User.self, from: Data(#"{"id":"me","name":"Robin","email":"","settings":{"time_format":"24"}}"#.utf8))
    data.projects = [Project(id: "p", name: "Home", color: "blue")]
    let state = Overview(data, today: today)
    func text(_ kind: String, _ changes: JSON = [:]) throws -> String { state.describe(try entry(1, kind, changes)) }
    #expect(try text("changed", ["due": ["from": [:], "to": ["due_date": "2026-01-08", "due_time": "17:00"]], "priority": ["from": 4, "to": 1]]) == "scheduled it for tomorrow 17:00 and set its priority to urgent")
    #expect(try text("changed", ["section": ["from": "A", "to": nil], "labels": ["from": .array(["a"]), "to": .array(["b"])]]) == "added @b, removed @a and moved it out of its section")
    #expect(try text("changed", ["assignee": ["from": nil, "to": ["id": "me", "name": "Robin"]], "description": true]) == "assigned it to you and changed its description")
    #expect(try text("completed", ["due": ["from": [:], "to": ["due_date": "2026-01-09"]]]) == "completed it, next on Friday" && text("moved_away", ["project_id": "p"]) == "moved it to Home")
    #expect(try text("summary", ["what": "imported", "count": 12]) == "imported 12 tasks" && text("unknown") == "changed it")

    let all = try (1...5).map { try entry($0, "added", minute: $0) } + [entry(6, "deleted", minute: 7)]
    let groups = state.grouped(all)
    #expect(groups.map(\.text) == ["added 5 tasks", "deleted it"] && groups[0].entries.count == 5)
    #expect(state.grouped(Array(all.prefix(3))).count == 3 && state.who(all[0]) == "You")
    #expect(ago(0, now: 30_000, today: today) == "just now" && ago(0, now: 120_000, today: today) == "2 minutes ago")
}

@Test func noticesTogether() throws {
    func notice(_ id: Int, _ kind: String = "assigned") throws -> Notice {
        try JSONDecoder().decode(Notice.self, from: Data(#"{"id":"\#(id)","kind":"\#(kind)","task_id":"t\#(id)","project_id":"p","name":"Milk","actor":"Sam","at":\#(1_000_000 - id)}"#.utf8))
    }
    let all = try (1...4).map { try notice($0) } + [notice(5, "comment")]
    let groups = groupNotices(all) { $0.readAt != nil }
    #expect(groups.map(\.ids.count) == [4, 1] && groups[0].isUnread)
    #expect(groupNotices(Array(all.suffix(3))) { _ in true }.map(\.ids.count) == [1, 1, 1])
}

@Test func devices() {
    #expect(describeDevice("Wobbo/0.1.1 (Android 16; Pixel 9)").name == "Wobbo app on Pixel 9" && describeDevice("Wobbo/0.1.1 (iOS 27.2; iPhone)") == ("Wobbo app on iPhone", true))
    #expect(describeDevice("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36") == ("Chrome on Linux", false))
    #expect(describeDevice("curl/8.1").name == "curl" && describeDevice("").name == "Unknown device")
}

@Test func findsWords() {
    #expect(startsWords("Café-garden (new)", wordsOf("cafe GAR")) && startsWords("@phone", wordsOf("pho")) && !startsWords("Groceries", wordsOf("ries")))
}
