import Foundation
import Testing
@testable import WobboCore

private let today = "2026-01-07" // A Wednesday.

/** What the server, the website and the Android app are tested with too. */
@Test func sharedRecurrenceCases() throws {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../tests/recurrence.json")
    let cases = try JSONDecoder().decode([[String?]].self, from: Data(contentsOf: file))
    #expect(cases.count > 20)
    for each in cases {
        #expect(nextOccurrence(rule: each[0]!, due: each[1]!, today: each[2]!) == each[3], "\(each[0]!) from \(each[1]!) on \(each[2]!)")
    }
}

@Test func sharedQuickAddCases() throws {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../tests/quickadd.json")
    let cases = try JSONDecoder().decode([JSON].self, from: Data(contentsOf: file)).compactMap(\.items)
    #expect(cases.count > 50)
    let context = QuickContext(
        today: today, now: "12:00", projects: [Project(id: "home", name: "Home"), Project(id: "garden", name: "Home garden")],
        sections: [ProjectSection(id: "doing", projectId: "home", name: "In progress")], members: ["home": [Member(id: "anna", name: "Anna Smith", email: "a@example.com")]], projectId: "inbox"
    )
    for each in cases { #expect(parse(each[0].text!, context).fields == each[1].fields!, "\(each[0].text!)") }
}

@Test func typingMore() {
    var context = QuickContext(today: today, now: "12:00")
    let text = "Read Friday tomorrow"
    context.ignored = parse(text, context).matches.map(\.span)
    #expect(context.ignored == [Span(start: 12, end: 20)])
    #expect(parse(text, context).dueDate == "2026-01-09")
    #expect(moveIgnored(context.ignored, before: text, after: "Re-read Friday tomorrow") == [Span(start: 15, end: 23)])
    #expect(moveIgnored(context.ignored, before: text, after: "Read Friday") == [])

    context.ignored = []
    let weekly = Schedule(dueDate: "2026-01-20", recurrence: "FREQ=WEEKLY")
    #expect(reschedule(weekly, parse("x at 9:00", context), today: today) == Schedule(dueDate: "2026-01-20", dueTime: "09:00", recurrence: "FREQ=WEEKLY"))
    #expect(reschedule(Schedule(dueDate: "2026-01-20"), parse("x every month", context), today: today).recurrence == "FREQ=MONTHLY;BYMONTHDAY=20")
}

@Test func describingRules() {
    let cases = [
        "FREQ=DAILY": "every day", "FREQ=WEEKLY;INTERVAL=2": "every 2 weeks", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR": "every weekday", "FREQ=WEEKLY;BYDAY=MO,TH": "every Mon, Thu",
        "FREQ=MONTHLY;BYMONTHDAY=-1": "every month on the last day", "FREQ=MONTHLY;BYMONTHDAY=22": "every month on the 22nd", "FREQ=MONTHLY;BYDAY=-1FR": "every last Friday of the month",
        "FREQ=WEEKLY;FLEX=1": "about every week", "FREQ=DAILY;FROM=DONE;UNTIL=20260301": "every! day until 1 Mar 2026",
    ]
    for (rule, text) in cases { #expect(describeRule(rule) == text) }
    #expect(formatTime("00:05", hour12: true) == "12:05 AM")
    #expect(formatTime("13:30", hour12: true) == "1:30 PM")
    #expect(formatTime("13:30", hour12: false) == "13:30")
}

@Test func moving() {
    let data = Snapshot(projects: [Project(id: "a", name: "A"), Project(id: "b", name: "B")], members: ["a": [Member(id: "x", name: "X"), Member(id: "y", name: "Y")], "b": [Member(id: "x", name: "X")]], tasks: [
        Task(id: "top", projectId: "a", sectionId: "s", assigneeId: "x", turns: ["x", "y"]), Task(id: "sub", projectId: "a", sectionId: "s", parentId: "top", assigneeId: "y"),
        Task(id: "other", projectId: "a", waitsFor: "sub"),
    ])
    let moved = data.changing("top", ["project_id": "b", "section_id": nil])
    #expect(moved.tasks.map(\.projectId) == ["b", "b", "a"])
    #expect(moved.tasks.map(\.assigneeId) == ["x", nil, nil])
    #expect(moved.tasks[0].turns == [] && moved.tasks[0].sectionId == nil)
    #expect(moved.tasks[1].parentId == "top")
    // It can wait for one in another project.
    #expect(moved.tasks[2].waitsFor == "sub")
    #expect(data.changing("sub", ["content": "New"]).tasks[1].content == "New")
    #expect(data.removing("top").tasks.map(\.id) == ["other"])
}

@MainActor @Test func groupsAndViews() {
    let data = Snapshot(projects: [Project(id: "p", name: "P", view: ["sort": "name", "group": "priority", "completed": true])], tasks: [
        Task(id: "b", projectId: "p", content: "Step 10", priority: 1), Task(id: "a", projectId: "p", content: "step 2", priority: 1), Task(id: "c", projectId: "p", content: "Café", dueDate: today),
    ])
    let state = Overview(data, today: today), project = data.projects[0]
    let view = state.options(.project, project)
    #expect(view == ViewOptions(sort: .name, group: .priority, completed: true))
    #expect(Page.project.changes(view) == project.view)
    #expect(state.groups(state.open, view, project).map { $0.tasks.map(\.id) } == [["a", "b"], ["c"]])
    #expect(state.search("cafe").map(\.id) == ["c"])
    #expect(arrange([Task(id: "1", dueTime: "09:00"), Task(id: "2"), Task(id: "3", dueTime: "08:00")], ids: ["2", "1", "3"]).map(\.id) == ["2", "3", "1"])
    #expect(withHidden(["c", "a"], tasks: [Task(id: "a", position: 1), Task(id: "hidden", position: 2), Task(id: "c", position: 3)]) == ["c", "a", "hidden"])
}

@Test func days() {
    for number in stride(from: -800_000, to: 2_900_000, by: 37) {
        let day = Day(number: number)
        #expect(Day(day.year, day.month, day.day).number == number)
    }
    #expect(Day("1970-01-01")?.number == 0)
    #expect(Day("2026-01-07")?.weekday == 2)
    #expect(Day("2026-02-29") == nil)
    #expect(Day("2024-02-29") != nil)
    #expect(addDays("2024-02-28", 2) == "2024-03-01")
    let moment = Date(timeIntervalSince1970: 1_767_826_800) // 23:00 UTC on 7 January 2026.
    #expect(localDate(moment, zone: TimeZone(identifier: "UTC")!) == "2026-01-07")
    #expect(localDate(moment, zone: TimeZone(identifier: "Europe/Amsterdam")!) == "2026-01-08")
    #expect(nextMidnight(after: moment, zone: TimeZone(identifier: "UTC")!) == moment.addingTimeInterval(3600))
}

@Test func writingDates() {
    let cases = ["2026-01-07": "Today", "2026-01-08": "Tomorrow", "2026-01-06": "Yesterday", "2026-01-11": "Sunday", "2026-02-05": "5 Feb", "2027-02-05": "5 Feb 2027", "2025-12-31": "31 Dec 2025"]
    for (date, text) in cases { #expect(formatDate(date, today: today) == text) }
    #expect(formatLongDate(today) == "Wednesday 7 January")
}

@MainActor @Test func todayLists() {
    let data = Snapshot(projects: [Project(id: "inbox", name: "Inbox"), Project(id: "old", name: "Old", archived: true)], tasks: [
        Task(id: "late", dueDate: "2026-01-05"),
        Task(id: "evening", dueDate: today, dueTime: "20:00"),
        Task(id: "morning", dueDate: today, dueTime: "08:00"),
        Task(id: "anytime", dueDate: today),
        Task(id: "done", dueDate: today, completedAt: 1),
        Task(id: "tomorrow", dueDate: "2026-01-08"),
        Task(id: "undated"),
        Task(id: "archived", projectId: "old", dueDate: today),
        Task(id: "waits", dueDate: today, waitUntil: "2026-01-08"),
        Task(id: "follows", dueDate: today, waitsFor: "undated"),
        Task(id: "part", parentId: "follows", dueDate: today),
        Task(id: "free", dueDate: today, waitUntil: today, waitsFor: "done"),
        // Flexible ones are never late, and can be done a bit early.
        Task(id: "ripe", dueDate: "2026-01-01", recurrence: "FREQ=WEEKLY;FLEX=1"),
        Task(id: "soon", dueDate: "2026-01-09", recurrence: "FREQ=WEEKLY;FLEX=1"),
        Task(id: "early", dueDate: "2026-01-12", recurrence: "FREQ=WEEKLY;FLEX=1"),
    ])
    let lists = TodayLists(Overview(data, today: today))
    #expect(lists.overdue.map(\.id) == ["late"])
    #expect(lists.now.map(\.id) == ["morning", "evening", "anytime", "free"])
    #expect(lists.good.map(\.id) == ["ripe", "soon"])
    #expect(lists.waiting == 3)
}

@MainActor @Test func forOthersAndPutAway() {
    let data = Snapshot(
        user: User(id: "me"), projects: [Project(id: "p", name: "P")], sections: [ProjectSection(id: "now", projectId: "p", name: "Now"), ProjectSection(id: "old", projectId: "p", name: "Old", position: 1, archived: true)],
        tasks: [Task(id: "mine", projectId: "p", dueDate: today, assigneeId: "me"), Task(id: "theirs", projectId: "p", dueDate: today, assigneeId: "bo"), Task(id: "away", projectId: "p", sectionId: "old", dueDate: today)]
    )
    let state = Overview(data, today: today), lists = TodayLists(state)
    #expect(lists.now.map(\.id) == ["mine"] && lists.others == 1)
    #expect(state.open.map(\.id) == ["mine", "theirs"] && state.sections(of: "p").map(\.id) == ["now"] && state.archivedSections(of: "p").map(\.id) == ["old"])
    #expect(state.source(project: data.projects[0], task: nil).count == 2 && state.context(projectId: "p").sections.count == 1)
}

@Test func ownNames() throws {
    let project = Project(id: "home", name: "Home", color: "red")
    let own = project.changed(["own_name": "House"])
    #expect([own.name, own.nameForAll, own.color] == ["House", "Home", "red"])
    let renamed = own.changed(["name": "Our home", "color": "blue"])
    #expect([renamed.name, renamed.nameForAll, renamed.color] == ["House", "Our home", "blue"])
    #expect(renamed.changed(["own_name": nil]).name == "Our home" && renamed.changed(["own_name": nil]).sharedName == nil)
}

@Test func ownLooks() throws {
    let text = #"{"id":"home","name":"Home","look":null,"own_look":true,"shared_look":{"tint":"pink","position":0}}"#
    let own = try JSONDecoder().decode(Project.self, from: Data(text.utf8))
    #expect(own.look == nil && own.ownLook && own.lookForAll?.tint == "pink")
    var tinted = Look()
    tinted.tint = "blue"
    let blue = own.withOwnLook(tinted)
    #expect(blue.look?.tint == "blue" && blue.lookForAll?.tint == "pink" && blue.withoutOwnLook().look?.tint == "pink" && !blue.withoutOwnLook().ownLook)
    #expect(blue.withSharedLook(nil).look == nil && blue.withSharedLook(nil).sharedLook == nil)
}

@Test func completing() {
    let people = [Member(id: "a", name: "A"), Member(id: "b", name: "B", disabled: true), Member(id: "c", name: "C")]
    let data = Snapshot(members: ["inbox": people], tasks: [
        Task(id: "once", dueDate: today), Task(id: "below", parentId: "once"), Task(id: "deeper", parentId: "below", completedAt: 5),
        Task(id: "weekly", dueDate: "2026-01-06", recurrence: "FREQ=WEEKLY", assigneeId: "a", waitUntil: "2026-01-04", turns: ["a", "b", "c"]),
        Task(id: "step", parentId: "weekly", completedAt: 3), Task(id: "next", waitsFor: "weekly"),
        Task(id: "monthly", dueDate: "2026-01-31", recurrence: "FREQ=MONTHLY"),
    ])
    func task(_ data: Snapshot, _ id: String) -> Task { data.tasks.first { $0.id == id }! }

    let once = data.completing("once", today: today, at: 9)
    #expect(task(once, "once").completedAt == 9)
    #expect(task(once, "below").completedAt == 9)
    #expect(task(once, "deeper").completedAt == 5)

    let weekly = data.completing("weekly", today: today, at: 9)
    #expect(task(weekly, "weekly").dueDate == "2026-01-13")
    #expect(task(weekly, "weekly").waitUntil == "2026-01-11")
    #expect(task(weekly, "weekly").assigneeId == "c")
    #expect(!task(weekly, "weekly").isDone)
    #expect(!task(weekly, "step").isDone)
    #expect(task(weekly, "next").waitsFor == nil)

    #expect(task(data.completing("monthly", today: today, at: 9), "monthly").recurrence == "FREQ=MONTHLY;BYMONTHDAY=31")
}

@Test func addresses() {
    #expect(serverAddresses(" Todo.example.com/ ") == ["https://todo.example.com", "http://todo.example.com"])
    #expect(serverAddresses("http://192.168.1.5:8080/today") == ["http://192.168.1.5:8080"])
    #expect(serverAddresses("HTTPS://example.com:443") == ["https://example.com"])
    #expect(serverAddresses("http://[::1]:8080") == ["http://[::1]:8080"])
    #expect(serverAddresses("not an address") == [])
    #expect(serverAddresses("") == [])
}

@Test func signInPage() {
    // The example of RFC 7636.
    let attempt = Attempt(server: "https://example.com", state: "s1", verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")
    #expect(attempt.challenge == "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM")
    #expect(attempt.page(device: "iPhone & co").absoluteString == "https://example.com/connect-app?challenge=\(attempt.challenge)&state=s1&device=iPhone%20%26%20co")
    #expect(attempt.code(from: URL(string: "com.timvisee.wobbo://signed-in?code=abc&state=s1")!) == "abc")
    #expect(attempt.code(from: URL(string: "com.timvisee.wobbo://signed-in?code=abc&state=other")!) == nil)
    #expect(attempt.code(from: URL(string: "https://example.com/?code=abc&state=s1")!) == nil)
    #expect(Attempt(server: "https://example.com").challenge.count == 43)
    #expect(Attempt(server: "https://example.com").verifier != Attempt(server: "https://example.com").verifier)
}

@Test func readingWhatTheServerSends() throws {
    let text = #"{"user":{"id":"u","name":"Robin","new_thing":1},"tasks":[{"id":"t","project_id":"p","content":"Hi","due_date":"2026-01-07","completed_at":null,"labels":["a"]}],"members":{"some_id":[{"id":"u","name":"Robin"}]}}"#
    let data = try JSONDecoder().decode(Snapshot.self, from: Data(text.utf8))
    #expect(data.user?.name == "Robin")
    #expect(data.tasks.first?.dueDate == "2026-01-07")
    #expect(data.tasks.first?.priority == 4)
    #expect(data.members["some_id"]?.count == 1)
    #expect(Api.sessionCookie("other=1; Path=/, session=abc; HttpOnly") == "abc")
    #expect(Api.sessionCookie(nil) == nil)
}

@Test func keepsWhatSomeoneElseChangedInALook() {
    var before = Look(), mine = Look(), now = Look()
    (before.tint, before.header) = ("pink", "hills")
    (now.tint, now.header, now.emoji) = ("pink", "city", "🎉")
    #expect(mergeLook(before, before, now) == now)
    (mine.tint, mine.header) = ("blue", "hills")
    #expect(mergeLook(before, mine, now).map { [$0.tint, $0.header, $0.emoji] } == ["blue", "city", "🎉"])
    (mine.header, mine.image, mine.position) = ("image", "x", 20)
    #expect(mergeLook(before, mine, now).map { [$0.header, $0.image, $0.emoji] } == ["image", "x", "🎉"])
    #expect(mergeLook(before, nil, before) == nil)
}

@Test func demosTellHowLongTheyStay() {
    func left(_ minutes: Int64) -> String { timeLeft(minutes * 60_000, 0) }
    #expect([left(1439), left(60), left(59), left(0), left(-5), left(7 * 24 * 60)] == ["23 hours", "1 hour", "59 minutes", "less than a minute", "less than a minute", "7 days"])
}
