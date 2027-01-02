import Foundation
import Testing
@testable import WobboCore

private let zone = TimeZone(identifier: "Europe/Amsterdam")!
private let day = "2026-01-07"
private func at(_ time: String, _ date: String = day) -> Date { reminderAt(date, time, zone: zone)! }

@MainActor private func state(_ settings: Fields, _ tasks: [Task]) -> Overview {
    Overview(Snapshot(user: User(id: "me", name: "Me", email: "", settings: ["time_format": "24"].merging(settings) { $1 }), tasks: tasks), today: day)
}

@MainActor @Suite struct ReminderTests {
    private func plan(_ state: Overview, _ now: Date, told: Set<String> = []) -> [Reminder] { reminders(state, after: now, told: told, zone: zone) }

    @Test func atTheirTime() {
        let tasks = [
            Task(id: "late", content: "Late", dueDate: day, dueTime: "09:00"), Task(id: "b", content: "Call", dueDate: day, dueTime: "17:00"), Task(id: "a", content: "Lunch", dueDate: day, dueTime: "12:30"),
            Task(id: "other", dueDate: day, dueTime: "13:00", assigneeId: "someone"), Task(id: "mine", dueDate: "2026-01-09", dueTime: "13:00", assigneeId: "me"), Task(id: "day", dueDate: day),
            Task(id: "done", dueDate: day, dueTime: "13:00", completedAt: 1),
        ]
        let found = plan(state([:], tasks), at("12:00"))
        #expect(found.map(\.taskId) == ["a", "b", "mine"])
        #expect(found[0] == Reminder(id: "due a 2026-01-07T12:30", at: at("12:30"), title: "Lunch", body: "12:30", taskId: "a", due: "2026-01-07T12:30"))
        #expect(plan(state(["notify_due": false], tasks), at("12:00")).isEmpty)
    }

    @Test func before() {
        let task = Task(id: "a", dueDate: day, dueTime: "12:30")
        let early = state(["notify_before": 30], [task])
        #expect(plan(early, at("11:00")).map(\.at) == [at("12:00")])
        // Planned too late for that, but not told twice.
        #expect(plan(early, at("12:10")).map(\.at) == [at("12:30")])
        #expect(plan(early, at("12:10"), told: ["due a 2026-01-07T12:30"]).isEmpty)
        // Once it repeats, that is another one.
        let next = state(["notify_before": 1440], [Task(id: "a", dueDate: "2026-01-09", dueTime: "12:30")])
        #expect(plan(next, at("12:10"), told: ["due a 2026-01-07T12:30"]).map(\.body) == ["Tomorrow at 12:30"])
        // At the same time the day before, also when the clocks change on March 29.
        #expect(reminderAt("2026-03-29", "12:00", minutesBefore: 1440, zone: zone) == at("12:00", "2026-03-28"))
        #expect(at("12:00", "2026-03-29").timeIntervalSince(at("12:00", "2026-03-28")) == 23 * 3600)
    }

    @Test func waiting() {
        let found = plan(state([:], [
            Task(id: "then", dueDate: "2026-01-10", dueTime: "09:00", waitUntil: "2026-01-09"), Task(id: "still", dueDate: "2026-01-10", dueTime: "09:00", waitUntil: "2026-01-12"),
        ]), at("12:00"))
        #expect(found.map(\.taskId) == ["then"])
    }

    @Test func theDay() {
        let overview = state(["notify_overview": true, "notify_overview_at": "08:00"], [
            Task(id: "old", content: "Old", dueDate: "2026-01-05"), Task(id: "a", content: "Now", dueDate: day), Task(id: "b", content: "Then", dueDate: "2026-01-08"),
        ])
        let found = plan(overview, at("07:00"))
        #expect(found.count == 7)
        #expect(found[0].title == "1 task today, 1 overdue" && found[0].body == "Now" && found[0].at == at("08:00"))
        #expect(found[1].title == "1 task today, 2 overdue" && found[1].body == "Then")
        #expect(plan(overview, at("09:00")).first?.id == "day 2026-01-08")
        #expect(plan(state(["notify_overview": true], []), at("07:00")).isEmpty)
    }

    @Test func notTooMany() {
        let tasks = (0..<100).map { Task(id: "\($0)", dueDate: addDays(day, 100 - $0), dueTime: "09:00") }
        let found = plan(state([:], tasks), at("12:00"))
        #expect(found.count == mostReminders && found.first?.taskId == "99")
    }

    @Test func fromOthers() throws {
        func notice(_ id: String, _ kind: String, read: Bool = false) -> Notice { Notice(id: id, kind: kind, projectId: "p", name: "Paint", actor: "Alex", body: "Which color?", readAt: read ? 1 : nil) }
        let items = [notice("7", "comment"), notice("6", "turn"), notice("5", "due"), notice("4", "assigned", read: true), notice("3", "sync"), notice("2", "assigned"), notice("1", "comment")]
        #expect(newNotices(items, since: "1", Settings(fields: [:])).map(\.id) == ["3"])
        #expect(newNotices(items, since: "1", Settings(fields: ["notify_assigned": true, "notify_comments": true])).map(\.id) == ["7", "6", "3", "2"])
        #expect(items[0].title == "Paint" && items[0].text == "Alex: Which color?")
        #expect(notice("1", "added").text == "Alex added you to this project" && notice("1", "owner").text == "Alex made you the owner of this project")
        let problem = Notice(id: "1", kind: "problem", projectId: "", name: "", body: "Backups fail\nThe disk is full")
        #expect(problem.title == "Backups fail" && problem.text == "The disk is full")
    }
}
