import SwiftUI
import WobboCore

struct TodayView: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones
    @Environment(AppModel.self) private var model
    @State private var stats: Stats?

    /** What was completed today. */
    private var done: Int { stats?.recent.count { localDate(ms: $0.at) == space.state.today } ?? 0 }
    /** For someone who is new, during a week or until they hide it. */
    private var isStarting: Bool { !space.state.settings.started && (space.state.user?.createdAt ?? 0) > now() - 7 * 86_400_000 }

    var body: some View {
        let state = space.state, lists = TodayLists(state), view = state.options(.today)
        PageList {
            ServerNotes()
            if isStarting { GettingStarted().listRowSeparator(.hidden) }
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
            WaitingHint(count: lists.waiting, page: .today, others: lists.others)
            if !lists.isEmpty, done > 0 {
                let goal = state.settings.goal
                Button { open(.completed) } label: { Label(goal > 0 && done < goal ? "\(done) of \(goal) completed today" : "\(done) completed today", systemImage: "checkmark").type(.footnote).foregroundStyle(tones.muted) }.buttonStyle(.plain).listRowSeparator(.hidden)
            }
        }
        .overlay {
            if !space.isEmpty, lists.isEmpty, !isStarting {
                ContentUnavailableView { Label { Text("You’re done for today") } icon: { Mascot(mood: done > 0 ? .happy : .calm) } } description: {
                    Text(done > 0 ? "You completed \(done) \(done == 1 ? "task" : "tasks"). Enjoy the rest of your day." : "Enjoy the rest of your day, or get ahead with something from Upcoming.")
                } actions: {
                    let next = state.forPage(.today, state.open).filter { ($0.dueDate ?? "") > state.today && !state.isWaiting($0) }.sorted { ($0.dueDate!, $0.dueTime ?? "") < ($1.dueDate!, $1.dueTime ?? "") }
                    let sameDay = next.count { $0.dueDate == next.first?.dueDate }
                    if let first = next.first { Button("\(formatDate(first.dueDate!, today: state.today)): \(first.name)\(sameDay > 1 ? " and \(sameDay - 1) more" : "")") { model.target = .upcoming }.type(.footnote).lineLimit(2) }
                }
            }
            if space.isEmpty { ProgressView() }
        }
        .loads("/stats?days=2", into: $stats)
        .animation(.default, value: state.data.tasks)
        .refreshable { await space.synchronize() }
        .navigationTitle("Today")
        .toolbar {
            ToolbarItem(placement: .topBarLeading) { Text(formatLongDate(state.today)).type(.footnote).foregroundStyle(.secondary).fixedSize() }.plain()
            if state.settings.uses(.plan) { ToolbarItem(placement: .secondaryAction) { Button("Plan my day", systemImage: "sun.max") { open(.plan) } } }
            ToolbarItem(placement: .secondaryAction) { ViewMenu(page: .today) }
            ToolbarItem(placement: .secondaryAction) { StartPageButton(page: "today") }
        }
        .adds(NewTask(dueDate: state.today))
    }
}

/** Opens the app with this page from now on. */
struct StartPageButton: View {
    @Environment(Space.self) private var space
    let page: String
    var body: some View { if space.state.settings.home != page { Button("Use as start page", systemImage: "house") { space.updateSettings(["home": .string(page)]) } } }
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
    @State private var sheet: TaskSheet?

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
                Button("Pick a date", systemImage: "calendar") { sheet = .date }
            }
            .type(.footnote).textCase(nil)
        }
        .sheets($sheet, for: moving)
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
        let everyones = state.open.filter { $0.dueDate != nil }, all = state.forPage(.upcoming, everyones)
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
                        Text(show(date, .dateTime.day().month().locale(Locale(identifier: "en_GB")))).foregroundStyle(.secondary)
                        Spacer()
                        Button("Add task on \(formatLongDate(date))", systemImage: "plus") { add(NewTask(dueDate: date)) }.labelStyle(.iconOnly)
                    }
                    .textCase(nil)
                }
            }
            if !later.isEmpty { Section { TaskRows(tasks: later) } header: { Heading("Later") } }
            Button("Show two more weeks") { count += 14 }
            WaitingHint(count: all.count - shown.count, page: .upcoming, others: everyones.count - all.count)
        }
        .refreshable { await space.synchronize() }
        .navigationTitle("Upcoming").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .secondaryAction) { ViewMenu(page: .upcoming) }
            ToolbarItem(placement: .secondaryAction) { StartPageButton(page: "upcoming") }
        }
        .adds(NewTask())
    }

    private func title(_ date: String) -> String {
        let text = formatDate(date, today: space.state.today)
        return ["Today", "Tomorrow"].contains(text) ? text : show(date, .dateTime.weekday(.wide))
    }
}

private struct GettingStarted: View {
    @Environment(\.add) private var add
    @Environment(\.open) private var open
    @Environment(\.openURL) private var openURL
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    /** These stay done when what someone tried is gone again. */
    @AppStorage("steps") private var finished = ""
    @State private var adding = false

    private struct Step: Identifiable {
        let id, icon, title, text: String
        let isDone: Bool
        let run: @MainActor () -> Void
    }

    private func finish(_ id: String) { if !finished.contains(id) { finished += "\(id) " } }
    private func website(_ path: String) { openURL(URL(string: space.account.server + path)!) }

    private var steps: [Step] {
        let state = space.state, isAdmin = state.user?.isAdmin == true
        var all: [Step] = []
        func add(_ id: String, _ icon: String, _ title: String, _ text: String, done: Bool = false, _ run: @escaping @MainActor () -> Void) { all.append(Step(id: id, icon: icon, title: title, text: text, isDone: done || finished.contains(id), run: run)) }
        if isAdmin { add("setup", "gearshape", "Set up your server", "Its name, who can join, and a check of HTTPS, email and backups") { finish("setup"); website("/setup") } }
        if let shared = state.activeProjects.first(where: { !$0.isInbox && $0.ownerId != state.me }) {
            add("open", "person.2", "Open \(shared.name)", "\(state.person(shared.id, shared.ownerId)?.name ?? "Someone") shares it with you, and changes show up for everyone in it") { finish("open"); open(.project(shared.id)) }
        }
        // Not what others wrote down in a shared project.
        add("task", "pencil", "Write down something to do", "Dates work as you say them, like “call mom tomorrow 17:00”", done: state.open.contains { $0.createdBy == state.me }) { self.add(NewTask()) }
        add("project", "list.bullet", "Give a bigger plan its own list", "For your home, a trip or work\(state.settings.uses(.templates) ? ", empty or from a template" : "")", done: state.data.projects.contains { !$0.isInbox && $0.ownerId == state.me }) { adding = true }
        add("import", "square.and.arrow.down", "Bring your tasks along", "Import them from another app, on the website") { finish("import"); website("/settings/data") }
        if isAdmin { add("invite", "person.badge.plus", "Invite your family or team", "They get an account of their own, and you choose what to share", done: state.data.members.values.contains { $0.count > 1 }) { website("/admin/people") } }
        return all
    }

    var body: some View {
        let steps = steps, left = steps.count { !$0.isDone }
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Mascot(mood: left > 0 ? .hello : .happy, size: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text("A good place to start").type(.headline)
                    Footnote(left > 0 ? "A few things to try, in any order. Hide this once you know your way around." : "That’s all of them, well done!")
                }
                Spacer(minLength: 0)
                Button("Hide these steps", systemImage: "xmark") { withAnimation { space.updateSettings(["started": true]) } }.labelStyle(.iconOnly).foregroundStyle(tones.muted)
            }
            ForEach(steps) { step in
                Button(action: step.run) {
                    HStack(spacing: 12) {
                        Image(systemName: step.isDone ? "checkmark" : step.icon).foregroundStyle(step.isDone ? tones.onAccent : tones.accent).frame(width: 36, height: 36).background(step.isDone ? tones.accent : tones.accentSoft, in: .rect(cornerRadius: 9 * theme.round))
                        VStack(alignment: .leading, spacing: 2) {
                            Text(step.title)
                            Footnote(step.text)
                        }
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .accessibilityValue(step.isDone ? "Done" : "")
            }
        }
        .buttonStyle(.plain).padding(14).background(tones.raised, in: .rect(cornerRadius: 16 * theme.round)).overlay { RoundedRectangle(cornerRadius: 16 * theme.round).strokeBorder(tones.line, lineWidth: 1) }
        .onChange(of: steps.filter(\.isDone).map(\.id), initial: true) { _, done in for id in done where ["task", "project"].contains(id) { finish(id) } }
        .sheet(isPresented: $adding) { ProjectSheet { open(.project($0)) } }
    }
}
