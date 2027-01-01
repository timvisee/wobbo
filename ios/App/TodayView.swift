import SwiftUI
import WobboCore

struct TodayView: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones

    var body: some View {
        let state = space.state, lists = TodayLists(state), view = state.options(.today)
        PageList {
            if state.suggestsPlanning {
                HStack(spacing: 11) {
                    Button { open(.plan) } label: { Label("Take a minute to plan your day", systemImage: "sun.max").frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()) }
                    Button("Not today", systemImage: "xmark") { withAnimation { space.updateSettings(["plan_later": .string(state.today)]) } }.labelStyle(.iconOnly).foregroundStyle(.secondary)
                }
                .buttonStyle(.plain).padding(13).background(tones.accentSoft, in: .rect(cornerRadius: 12 * theme.round)).listRowSeparator(.hidden)
            }
            if view.group == .date {
                if !lists.overdue.isEmpty { Section { TaskRows(tasks: lists.overdue) } header: { OverdueHeader(tasks: lists.overdue) } }
                if !lists.now.isEmpty { Section { TaskRows(tasks: lists.now, showDate: false, canMove: view.sort == .date, onOrder: space.saveOrder) } header: { if !lists.overdue.isEmpty { Heading("Today") } } }
            } else {
                ForEach(state.groups(lists.overdue + lists.now, view)) { group in
                    Section { TaskRows(tasks: group.tasks, showProject: view.group != .project, showDate: false) } header: { if !group.title.isEmpty { Heading(group.title) } }
                }
            }
            if !lists.good.isEmpty { Section { TaskRows(tasks: lists.good) } header: { Heading("Good time for") } }
            WaitingHint(count: lists.waiting, page: .today)
        }
        .overlay {
            if !space.isEmpty, lists.isEmpty { ContentUnavailableView("You’re done for today", systemImage: "checkmark.circle", description: Text("Enjoy the rest of your day, or get ahead with something from Upcoming.")) }
            if space.isEmpty { ProgressView() }
        }
        .animation(.default, value: state.data.tasks)
        .refreshable { await space.synchronize() }
        .navigationTitle("Today")
        .toolbar {
            ToolbarItem(placement: .topBarLeading) { Text(formatLongDate(state.today)).type(.footnote).foregroundStyle(.secondary).fixedSize() }.plain()
            if state.settings.uses(.plan) { ToolbarItem(placement: .secondaryAction) { Button("Plan my day", systemImage: "sun.max") { open(.plan) } } }
            ToolbarItem(placement: .secondaryAction) { ViewMenu(page: .today) }
        }
        .adds(NewTask(dueDate: state.today))
    }
}

extension ToolbarContent {
    /** Without the glass that newer versions put behind it. */
    @ToolbarContentBuilder func plain() -> some ToolbarContent {
        if #available(iOS 26, *) { sharedBackgroundVisibility(.hidden) } else { self }
    }
}

struct OverdueHeader: View {
    @Environment(Space.self) private var space
    let tasks: [Task]
    @State private var picking = false

    var body: some View {
        // Others planned theirs, so leave those alone unless there is nothing else.
        let mine = tasks.filter { $0.assigneeId == nil || $0.assigneeId == space.state.me }
        let moving = mine.isEmpty ? tasks : mine
        HStack {
            Heading("Overdue")
            Spacer()
            Menu("Move \(mine.count < tasks.count && !mine.isEmpty ? "yours" : "all")") {
                Button("To today", systemImage: "star") { move(moving, space.state.today) }
                Button("To tomorrow", systemImage: "sunrise") { move(moving, day(space.state.today, plus: 1)) }
            }
            .type(.footnote).textCase(nil)
        }
    }

    /** Only the day, as times and repeats stay. */
    private func move(_ tasks: [Task], _ date: String) { withAnimation { space.update(tasks, done: "moved to \(inText(date, today: space.state.today))", ["due_date": .string(date)]) } }
}

struct UpcomingView: View {
    @Environment(Space.self) private var space
    @Environment(\.add) private var add
    @State private var count = 14

    var body: some View {
        let state = space.state, today = state.today, view = state.options(.upcoming)
        let all = state.forPage(.upcoming, state.open).filter { $0.dueDate != nil }
        let shown = state.sorted(view.waiting ? all : all.filter { !state.isWaiting($0) }, view)
        // Flexible tasks move along with today until they're done.
        let byDay = Dictionary(grouping: shown) { $0.isFlexible ? max($0.dueDate!, today) : $0.dueDate! }
        let days = (0..<count).map { day(today, plus: $0) }
        let overdue = shown.filter { isOverdue($0, today: today) }
        let later = shown.filter { $0.dueDate! > days.last! }
        PageList {
            if !overdue.isEmpty { Section { TaskRows(tasks: overdue) } header: { OverdueHeader(tasks: overdue) } }
            ForEach(days, id: \.self) { date in
                Section {
                    TaskRows(tasks: byDay[date] ?? [], showDate: false)
                } header: {
                    HStack(alignment: .firstTextBaseline) {
                        Text(title(date)).type(.headline).foregroundStyle(date == today ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                        Text(toDate(date).formatted(.dateTime.day().month().locale(Locale(identifier: "en_GB")))).foregroundStyle(.secondary)
                        Spacer()
                        Button("Add task on \(formatLongDate(date))", systemImage: "plus") { add(NewTask(dueDate: date)) }.labelStyle(.iconOnly)
                    }
                    .textCase(nil)
                }
            }
            if !later.isEmpty { Section { TaskRows(tasks: later) } header: { Heading("Later") } }
            Button("Show two more weeks") { count += 14 }
            WaitingHint(count: all.count - shown.count, page: .upcoming)
        }
        .refreshable { await space.synchronize() }
        .navigationTitle("Upcoming").navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .secondaryAction) { ViewMenu(page: .upcoming) } }
        .adds(NewTask())
    }

    private func title(_ date: String) -> String {
        let text = formatDate(date, today: space.state.today)
        return ["Today", "Tomorrow"].contains(text) ? text : toDate(date).formatted(.dateTime.weekday(.wide))
    }
}
