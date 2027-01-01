import Foundation
import Testing
@testable import WobboCore

private let today = "2026-01-07" // A Wednesday.

func todo(_ content: String, _ fields: Fields = [:]) -> Task {
    let all: Fields = ["id": .string(content), "project_id": "own", "content": .string(content), "position": 1, "created_at": 0]
    return try! JSONDecoder().decode(Task.self, from: JSONEncoder().encode(all + fields))
}

@Test func planning() {
    func plan(_ tasks: Task...) -> [String] { toPlan(tasks, today: today, me: "me", owned: ["own"]).map { "\($0.reason) \($0.task.content)" } }
    #expect(plan(
        todo("someday"), todo("urgent", ["priority": 1]), todo("thursday", ["due_date": "2026-01-08"]), todo("next week", ["due_date": "2026-01-14"]),
        todo("noon", ["due_date": .string(today), "due_time": "12:00"]), todo("any time", ["due_date": .string(today)]), todo("late", ["due_date": "2026-01-02"]), todo("later", ["due_date": "2025-12-31"])
    ) == ["overdue later", "overdue late", "today noon", "today any time", "soon thursday", "important urgent"])
    #expect(plan(
        todo("mine", ["due_date": .string(today), "project_id": "shared", "assignee_id": "me"]), todo("theirs", ["due_date": .string(today), "assignee_id": "other"]), todo("nobody", ["due_date": .string(today), "project_id": "shared"]),
        todo("daily", ["due_date": "2026-01-08", "recurrence": "FREQ=DAILY"]), todo("daily today", ["due_date": .string(today), "recurrence": "FREQ=DAILY"])
    ) == ["today mine", "today daily today"])
    let tasks = [todo("a"), todo("b"), todo("c"), todo("9", ["due_time": "09:00"]), todo("17", ["due_time": "17:00"])]
    #expect(arrange(tasks, ids: ["17", "c", "9", "a", "b"]).map(\.id) == ["9", "c", "17", "a", "b"])
    #expect(arrange(tasks, ids: ["c"]).map(\.id) == ["c", "a", "b", "9", "17"])
}

@Test func howFullADayIs() {
    func times(_ count: Int, _ back: Int) -> [String] { Array(repeating: addDays(today, -back), count: count) }
    #expect(usualPace(times(4, 1) + times(9, 5), today: today) == nil)
    #expect(usualPace(times(3, 7) + times(4, 14) + times(30, 21) + times(3, 28) + times(9, 0), today: today) == Pace(count: 4, period: "on a Wednesday"))
    #expect(usualPace([1, 2, 5, 6, 8, 15].flatMap { times(2, $0) }, today: today) == Pace(count: 2, period: "a day"))
    #expect(describeDay(planned: 0, done: 0, pace: Pace(count: 5, period: "a day")).text == "Nothing planned yet. You usually finish about 5 a day.")
    #expect(describeDay(planned: 5, done: 1, pace: Pace(count: 5, period: "a day")).over)
}

@Test func countingWhatIsDone() {
    #expect(periods(today: today, .week, weekStart: 6).suffix(2) == ["2025-12-28", "2026-01-04"])
    #expect(periods(today: today, .month, weekStart: 0).first == "2025-02-01")
    #expect(periods(today: today, .day, weekStart: 0).count == 30)
    let days: Set = ["2026-01-06", "2026-01-05", "2026-01-02", "2026-01-01", "2025-12-31"]
    #expect(streak(days, today: today) == 2 && longestStreak(days) == 3 && streak([], today: today) == 0 && longestStreak([]) == 0)
    #expect(busiestWeekday([today: 40, "2026-01-06": 5]) == "Wednesday" && busiestWeekday([today: 4]) == nil)
    #expect(thresholds([]) == [1, 2, 3, 4] && thresholds([1, 1, 2, 3, 50, 0]) == [1, 2, 3, 4] && levelOf(0, [1, 2, 3, 4]) == 0 && levelOf(9, [1, 2, 3, 4]) == 4)
    let weeks = weeksUntil(today, weekStart: 0)
    #expect(weeks.count == 53 && weeks.last == Week(days: ["2026-01-05", "2026-01-06", "2026-01-07"], month: "Jan") && weeks[0].days[0] == "2025-01-06")
}

/** Going through a day and back. Without a server, so everything stays on the device. */
@MainActor @Test func goingThroughADay() throws {
    let day = localDate(), before = addDays(day, -2), folder = FileManager.default.temporaryDirectory.appendingPathComponent(newId())
    defer { try? FileManager.default.removeItem(at: folder) }
    let snapshot: JSON = [
        "user": ["id": "me", "name": "Me", "email": "", "settings": [:]], "projects": .array([["id": "own", "name": "Home", "owner_id": "me"]]),
        "tasks": .array([("late", before, JSON.null), ("daily", before, "FREQ=DAILY"), ("now", day, .null)].map { id, due, rule in ["id": .string(id), "project_id": "own", "content": .string(id), "due_date": .string(due), "recurrence": rule, "position": 1, "created_at": 0] }),
    ]
    let data = try JSONDecoder().decode(Snapshot.self, from: JSONEncoder().encode(snapshot))
    let space = Space(Account(server: "http://127.0.0.1:1", userId: "me", name: "Me", email: "", session: nil), storage: Storage(folder: folder), userAgent: "test", data: data)
    let planning = space.planning
    planning.open()
    #expect(planning.progress.total == 3)
    func next() -> ToPlan { planning.progress.current! }
    let first = next().task.id
    planning.choose(next(), ["due_date": .string(day)])
    #expect(space.state.task(first)?.dueDate == day && planning.progress.number == 2)
    planning.goBack()
    #expect(space.state.task(first)?.dueDate == before && planning.progress.number == 1)
    while let item = planning.progress.current {
        switch item.task.id {
        case "late": planning.letGo(item)
        case "daily": planning.letGo(item)
        default: planning.complete(item)
        }
    }
    #expect(space.state.task("late")?.dueDate == nil && space.state.task("daily")!.dueDate! >= day && space.state.task("now")?.isDone == true)
    planning.goBack()
    #expect(space.state.task("now")?.isDone == false && planning.progress.current?.task.id == "now")
    planning.choose(next(), ["due_date": .string(day)])
    space.saveOrder(planning.myDay.map(\.id).reversed())
    #expect(space.state.plannedOrder?.contains("now") == true && !space.state.suggestsPlanning)
}
