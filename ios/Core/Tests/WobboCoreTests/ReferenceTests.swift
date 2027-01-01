import Foundation
import Testing
@testable import WobboCore

private let today = "2026-01-07"
private let server = "https://todo.example.com"

private func withTasks() -> QuickContext {
    var context = QuickContext(today: today, now: "12:00", projects: [Project(id: "home", name: "Home")], projectId: "own")
    context.tasks = { [Task(id: "paint", projectId: "own", content: "Buy paint"), Task(id: "more", projectId: "own", content: "Buy paint on friday"), Task(id: "far", projectId: "home", content: "Call Sam")] }
    return context
}
private func refs(_ text: String, _ change: (inout QuickContext) -> Void = { _ in }) -> [String?] {
    var context = withTasks()
    change(&context)
    let found = parse(text, context)
    return [found.content, found.waitsFor, found.refs.map(\.id).joined(separator: ","), found.dueDate]
}

@Test func waitingForAnotherTask() {
    #expect(refs("Paint the wall wait until &Buy paint") == ["Paint the wall", "paint", "", nil])
    #expect(refs("Paint the wall, hide till &buy paint tomorrow") == ["Paint the wall", "paint", "", "2026-01-08"])
    // The longest name, which can have a date in it.
    #expect(refs("Paint wait until &buy paint on friday") == ["Paint", "more", "", nil])
    // Only in the same project, which can be typed after it.
    #expect(refs("Paint wait until &Call Sam") == ["Paint wait until Call Sam", nil, "far", nil])
    #expect(refs("Paint wait until &Call Sam #Home") == ["Paint", "far", "", nil])
    #expect(refs("Paint wait until &Buy paint") { $0.canWait = { _ in false } } == ["Paint wait until Buy paint", nil, "paint", nil])
    #expect(refs("Paint wait until &Buy paint") { $0.waiting = false } == ["Paint wait until Buy paint", nil, "paint", nil])
}

@Test func mentioningOtherTasks() {
    #expect(refs("Ask Bo about &buy paint today") == ["Ask Bo about buy paint", nil, "paint", today])
    #expect(refs("&Call Sam, then &Buy paint and &call sam") == ["Call Sam, then Buy paint and call sam", nil, "far,paint", nil])
    for text in ["Salt & pepper", "R&D", "Ask about &nothing", "B&Buy paint", "&", "a & Buy paint"] { #expect(refs(text) == [text, nil, "", nil]) }
    #expect(refs("🎉 &Buy paint tomorrow") == ["🎉 Buy paint", nil, "paint", "2026-01-08"])
    let link = #"[Buy \*paint\* (red)](https://todo.example.com/today?task=paint)"#
    #expect(linkTo("\(server)/", Task(id: "paint", content: #"Buy \*paint\* [red]"#)) == link && plainOf(link) == "Buy *paint* (red)")
    for name in ["Buy paint", "a_b_c ~~no~~", "back\\slash"] { #expect(plainOf("[\(name.map { "\\`*_~".contains($0) ? "\\\($0)" : String($0) }.joined())](\(server)/x)") == name) }
}

@Test func aNameGoesToTheFieldAndBack() {
    let paint = Task(id: "paint", content: "Buy **blue** paint"), twin = Task(id: "twin", content: "Buy blue paint")
    let old = linkTo(server, Task(id: "paint", content: "Buy paint")), link = linkTo(server, paint)
    func again(_ content: String, _ more: String = "") -> [String] {
        let (text, refs) = toTyped(content, idIn: { taskIn($0, server: server) }) { $0 == "paint" ? paint : nil }
        var context = withTasks()
        (context.tasks, context.refs, context.link) = ({ [twin] }, refs, { linkTo(server, $0) })
        context.ignored = recognized(text, context)
        return [text, parse(text + more, context).content]
    }
    #expect(again("Ask Sam about \(old), or not") == ["Ask Sam about &Buy blue paint, or not", "Ask Sam about \(link), or not"])
    #expect(again(old, " tomorrow") == ["&Buy blue paint", link])
    #expect(again("**Wait** until \(old)") == ["**Wait** until &Buy blue paint", "**Wait** until \(link)"])
    let gone = linkTo(server, Task(id: "gone", content: "Sand walls"))
    #expect(again("\(gone) and \(old)") == ["&Sand walls and &Buy blue paint", "\(gone) and \(link)"])
    for text in ["See [this](https://elsewhere.example/today?task=x)", "(\(link))", "Salt & pepper"] { #expect(again(text) == [text, text]) }
    #expect(fitting(String(repeating: "x", count: 1990) + " \(link)") == String(repeating: "x", count: 1990) + " Buy blue paint")
    #expect(Task(id: "a", content: "*Ask* about \(link)").name == "Ask about Buy blue paint" && hasLinks("Ask \(link)") && !hasMarks("Ask & wait"))
}

@MainActor @Test func suggestingTasks() {
    var data = Snapshot(projects: [Project(id: "p", name: "P"), Project(id: "q", name: "Q")], tasks: [
        Task(id: "stove", projectId: "p", content: "Fix the **stove**"), Task(id: "hike", projectId: "q", content: "Hike to the glacier"), Task(id: "cook", projectId: "p", content: "Cook", position: 1, waitsFor: "stove"),
        Task(id: "pan", projectId: "p", parentId: "cook", content: "Find a pan", position: 2),
    ])
    data.mentioned = [Mentioned(id: "done", content: "Painted")]
    let state = Overview(data, today: today)
    func all(_ text: String, own: String? = nil) -> [String] { state.suggestions(for: text, parse(text, state.context(projectId: "p")), projectId: "p", subtask: false, own: own).all.map(\.label) }
    #expect(all("Dinner wait until ") == ["Tomorrow", "Next week", "Pick a date…", "&Fix the stove", "&Cook", "&Find a pan"])
    #expect(all("Dinner wait until stov") == ["&Fix the stove"] && all("Dinner wait until &to") == ["&Fix the stove"] && all("Dinner wait until tom") == ["Tomorrow"])
    // Not in circles.
    #expect(!all("wait until &", own: "stove").contains("&Cook") && !all("wait until &", own: "stove").contains("&Find a pan") && all("wait until &", own: "pan") == ["&Fix the stove"])
    #expect(all("Ask about &") == ["&Fix the stove", "&Cook", "&Find a pan", "&Hike to the glacier"] && all("Ask about &hik") == ["&Hike to the glacier"])
    #expect(all("Ask about &Hike to the glacier ").isEmpty && all("Dinner wait until tomorrow ").isEmpty && all("Salt & ").isEmpty)
    #expect(state.mentioned("done")?.isDone == true && state.mentioned("hike")?.name == "Hike to the glacier" && state.mentioned("no") == nil)
}
