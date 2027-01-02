// Pieces that several screens use.

import SwiftUI
import WobboCore

/** Where people can go. */
enum Route: Hashable {
    case task(String), project(String), label(String), assigned, waiting, completed, settings, reminders, appearance, features, plan, statistics, templates, labels, notices, activity(String?), trash, found(String), general, account, data, tips, about

    /** A task covers those. */
    var hasTabs: Bool { if case .task = self { false } else { true } }
}

/** Something to do for what is inside. This stays the same one, as everything that gets a new one is drawn again. */
@MainActor final class Act<Value> {
    private var run: (Value) -> Void = { _ in }
    nonisolated init() {}
    func callAsFunction(_ value: Value) { run(value) }
    func does(_ run: @escaping (Value) -> Void) -> Self {
        self.run = run
        return self
    }
}

extension EnvironmentValues {
    /** Opens something on top of the current page. */
    @Entry var open = Act<Route>()
    /** Shows the sheet to add a task. */
    @Entry var add = Act<NewTask>()
}

/** A tab with its own pages. */
struct Pages<Content: View>: View {
    @Environment(AppModel.self) private var model
    @Environment(Selection.self) private var selection: Selection?
    @Environment(Space.self) private var space
    @Binding var path: [Route]
    @ViewBuilder let content: Content
    @State private var opening = Act<Route>()
    @State private var replacing = Act<Route>()
    @State private var links = Links()

    var body: some View {
        NavigationStack(path: $path) {
            content.selects().navigationDestination(for: Route.self) { route in
                Group { switch route {
                case .task(let id): TaskView(id: id).id(id)
                case .project(let id): ProjectView(id: id)
                case .label(let name): LabelPage(name: name)
                case .assigned: QueryView(page: .assigned, title: "Assigned to me") { state in state.open.filter { $0.assigneeId == state.me } }
                case .waiting: QueryView(page: .waiting, title: "Waiting") { $0.waitingTasks }
                case .completed: CompletedView()
                case .settings: SettingsView()
                case .reminders: ReminderSettings()
                case .appearance: AppearanceSettings()
                case .features: FeatureSettings()
                case .plan: PlanView()
                case .statistics: StatisticsView()
                case .templates: TemplatesView()
                case .labels: LabelsView()
                case .notices: NoticesView()
                case .activity(let project): ActivityView(projectId: project)
                case .trash: TrashView()
                case .found(let text): CompletedView(search: text)
                case .general: GeneralSettings()
                case .account: AccountView()
                case .data: DataSettings()
                case .tips: TipsView()
                case .about: AboutView()
                } }
                // A task has a field at the bottom, and no tasks to select.
                .selects(if: route.hasTabs)
            }
        }
        .onChange(of: path) { selection?.clear() }
        // Links to other tasks and pages stay in the app.
        .environment(\.openURL, links.does { [path = $path, space, model] url in
            if let page = space.pageIn(url.absoluteString) {
                model.target = Target(page, space.state)
                return .handled
            }
            guard let id = space.taskIn(url.absoluteString) else { return .systemAction }
            if path.wrappedValue.last != .task(id) { path.wrappedValue.append(.task(id)) }
            return .handled
        })
        .environment(\.open, opening.does { [path = $path] route in if path.wrappedValue.last != route { path.wrappedValue.append(route) } })
        .environment(\.replace, replacing.does { [path = $path] route in
            var still = Transaction()
            still.disablesAnimations = true
            withTransaction(still) { path.wrappedValue = path.wrappedValue.dropLast() + [route] }
        })
    }
}

/** Like `Act`, for links in text. */
@MainActor private final class Links {
    private var run: (URL) -> OpenURLAction.Result = { _ in .systemAction }
    private lazy var action = OpenURLAction { [unowned self] in run($0) }
    func does(_ run: @escaping (URL) -> OpenURLAction.Result) -> OpenURLAction {
        self.run = run
        return action
    }
}

extension Color {
    init(rgb: UInt32) { self.init(red: Double(rgb >> 16 & 0xff) / 255, green: Double(rgb >> 8 & 0xff) / 255, blue: Double(rgb & 0xff) / 255) }
}

/** A task in a list. */
struct TaskRow: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @Environment(\.around) private var around
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var page
    let task: Task
    var showProject = true
    var showDate = true
    var isGrouped = false
    /** On a board, where holding it is for moving. */
    var isCard = false
    /** How deep it is within tasks that are unfolded. */
    var level = 0
    /** Whether its subtasks are shown below it. */
    var unfolded: Binding<Bool>?
    @Environment(Selection.self) private var selection: Selection?
    @State private var sheet: TaskSheet?
    /** Shown as done before it goes away. */
    @State private var completing = false

    private var state: Overview { space.state }
    private var tones: Tones { isGrouped ? page : theme.tasks ?? page }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            if let selection, selection.isOn {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle.dotted").font(.title2).foregroundStyle(isSelected ? tones.accent : tones.muted).frame(minWidth: 32, minHeight: 32).besideText().accessibilityHidden(true)
            } else { CheckButton(task: task, done: task.isDone || completing, toggle: toggle) }
            Tappable(hasLinks: selection?.isOn != true && hasLinks(task.content)) { if let selection, selection.isOn { selection.toggle(task.id) } else {
                Trail.open(task.id, from: around.ids)
                open(.task(task.id))
            } } content: {
                VStack(alignment: .leading, spacing: 3) {
                    TaskName(task.content).strikethrough(task.isDone).foregroundStyle(task.isDone ? .secondary : .primary)
                    if !task.description.isEmpty, !task.isDone {
                        let summary = summaryOf(task.description)
                        if !summary.isEmpty { Text(summary).type(.footnote).foregroundStyle(.secondary).lineLimit(1) }
                    }
                    if !details.isEmpty { Wrapped { ForEach(details, id: \.text) { $0.view } }.type(.caption).lineLimit(1) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityHint(selection?.isOn == true ? "Selects the task" : "Opens the task").accessibilityAddTraits(isSelected ? .isSelected : [])
            if state.isShared(task.projectId), let person = state.person(task.projectId, task.assigneeId) {
                Avatar(id: person.id, name: person.name, size: 24)
                    .overlay(alignment: .bottomTrailing) {
                        // They take turns.
                        if task.turns.count > 1 { Image(systemName: "arrow.triangle.2.circlepath").font(.system(size: 8, weight: .bold)).foregroundStyle(tones.muted).padding(2).background(tones.background, in: .circle).offset(x: 5, y: 4) }
                    }
                    .besideText().accessibilityLabel("For \(person.id == state.me ? "you" : person.name)")
            }
            if let unfolded, state.subtasks(of: task.id).contains(where: { !$0.isDone }) {
                Button { withAnimation(.snappy) { unfolded.wrappedValue.toggle() } } label: {
                    Image(systemName: "chevron.right").imageScale(.small).foregroundStyle(tones.muted).rotationEffect(.degrees(unfolded.wrappedValue ? 90 : 0)).frame(width: 30, height: 32).contentShape(Rectangle().inset(by: -7))
                }
                .buttonStyle(.plain).accessibilityLabel(unfolded.wrappedValue ? "Hide subtasks" : "Show subtasks")
            }
        }
        .padding(.leading, CGFloat(level) * 26)
        .sensoryFeedback(.selection, trigger: isSelected)
        .taskRow(isGrouped: isGrouped)
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            if !task.isDone { Button("Complete", systemImage: "checkmark", action: toggle).tint(.green) }
        }
        .swipeActions(edge: .trailing) {
            Button("Delete", systemImage: "trash", role: .destructive) { space.delete([task]) }.tint(.red)
            Button("Date", systemImage: "calendar") { sheet = .date }.tint(.orange)
        }
        .modifier(Held(hasMenu: !isCard && selection?.isOn != true, isSelecting: selection?.isOn == true) {
            if let selection { Button("Select", systemImage: "checkmark.circle.badge.plus") { withAnimation { selection.toggle(task.id) } } }
            Button("Today", systemImage: "star") { space.setSchedule([task], moved(to: state.today)) }
            Button("Tomorrow", systemImage: "sunrise") { space.setSchedule([task], moved(to: day(state.today, plus: 1))) }
            if let next = QuickDay.due(state.today).first(where: { $0.name == "Next week" }) { Button(next.name, systemImage: next.icon) { space.setSchedule([task], moved(to: next.date)) } }
            Button("Pick a date", systemImage: "calendar") { sheet = .date }
            PriorityMenu(value: task.priority) { space.update(task, ["priority": JSON($0)]) }
            Button("Labels", systemImage: "tag") { sheet = .labels }
            TaskMenuItems(task: task) { sheet = $0 }
        })
        .sheets($sheet, for: [task])
    }

    private var isSelected: Bool { selection?.ids.contains(task.id) == true }

    private func moved(to date: String) -> Schedule { Schedule(dueDate: date, dueTime: task.dueTime, recurrence: task.recurrence) }

    private func toggle() {
        guard !completing else { return }
        if task.isDone { return space.reopen(task) }
        withAnimation(.snappy) { completing = true }
        Job {
            try? await Job.sleep(for: .milliseconds(350))
            withAnimation { _ = space.complete(task) }
            completing = false
        }
    }

    private struct Detail {
        let text: String
        /** What to say instead. */
        var spoken: String?
        var icon: String?
        var color: Color?
        /** The color of a project. */
        var dot: Color?
        @MainActor var view: some View {
            HStack(spacing: 3) {
                if let icon { Image(icon: icon).imageScale(.small) }
                if let dot { Circle().fill(dot).frame(width: 7, height: 7).padding(.trailing, 1) }
                if !text.isEmpty { Text(text) }
            }
            .foregroundStyle(color.map(AnyShapeStyle.init) ?? AnyShapeStyle(.secondary))
            .accessibilityElement(children: .ignore).accessibilityLabel(spoken ?? text)
        }
    }

    private var details: [Detail] {
        var all: [Detail] = []
        let late = isOverdue(task, today: state.today)
        if let date = task.dueDate, !task.isFlexible, showDate || late || task.dueTime != nil {
            let text = showDate || late ? state.describe(task.schedule) : formatTime(task.dueTime!, hour12: state.hour12)
            all.append(Detail(text: text, spoken: task.recurrence == nil ? nil : "\(text), repeats", icon: task.recurrence == nil ? nil : "repeat", color: late ? tones.overdue : !showDate ? nil : date == state.today ? tones.today : date == day(state.today, plus: 1) ? tones.tomorrow : nil))
        } else if task.recurrence != nil { all.append(Detail(text: task.isFlexible ? describeRule(task.recurrence!) : "", spoken: task.isFlexible ? nil : "Repeats", icon: "repeat")) }
        if task.isFlexible, !task.isDone, isGoodTime(task, today: state.today) { all.append(Detail(text: describeRipeness(task, today: state.today))) }
        if state.isWaiting(task) { all.append(Detail(text: state.describeWait(until: task.waitUntil, for: task.waitsFor), icon: waitIcon)) }
        let held = task.isDone ? 0 : state.waiting(for: task.id).count
        if held > 0 { all.append(Detail(text: "\(held) waiting for this", icon: waitIcon)) }
        let below = state.subtasks(of: task.id)
        if !below.isEmpty { all.append(Detail(text: "\(below.count(where: \.isDone))/\(below.count)", spoken: "\(below.count(where: \.isDone)) of \(below.count) subtasks done", icon: "checklist")) }
        if task.commentCount > 0 { all.append(Detail(text: "\(task.commentCount)", spoken: task.commentCount == 1 ? "1 comment" : "\(task.commentCount) comments", icon: "bubble")) }
        if showProject, let project = state.project(task.projectId), !project.isInbox {
            let emoji = state.look(of: project.id)?.emoji
            all.append(Detail(text: emoji.map { "\($0) \(project.name)" } ?? project.name, spoken: project.name, dot: emoji == nil ? Color(rgb: projectColor(project.color)) : nil))
        }
        return all + task.labels.map { Detail(text: "@\($0)", color: tones.label($0, state)) }
    }
}

private struct Held<Items: View>: ViewModifier {
    let hasMenu: Bool
    let isSelecting: Bool
    @ViewBuilder let items: Items
    @ViewBuilder func body(content: Content) -> some View { if hasMenu { content.contextMenu { items } } else { content.accessibilityActions { if !isSelecting { items } } } }
}

/** Puts a circle in the middle of the first line next to it. By itself it ends up higher, as it's larger than the text. */
private struct BesideText: ViewModifier {
    /** Half the height of a capital. */
    @ScaledMetric private var middle: CGFloat
    init(_ style: Font.TextStyle) { _middle = ScaledMetric(wrappedValue: style == .title3 ? 7 : 6, relativeTo: style) }
    func body(content: Content) -> some View { content.alignmentGuide(.firstTextBaseline) { [middle] in $0[VerticalAlignment.center] + middle } }
}
extension View {
    func besideText(_ style: Font.TextStyle = .body) -> some View { modifier(BesideText(style)) }
}

/** Next to each other, and below that what doesn't fit. */
struct Wrapped: Layout {
    var spacing: CGFloat = 8
    var lineSpacing: CGFloat = 2

    private func places(_ width: CGFloat, _ views: Subviews) -> (places: [CGRect], size: CGSize) {
        var places: [CGRect] = [], x: CGFloat = 0, y: CGFloat = 0, height: CGFloat = 0, widest: CGFloat = 0
        for view in views {
            let wanted = view.sizeThatFits(.unspecified), size = wanted.width > width ? view.sizeThatFits(ProposedViewSize(width: width, height: nil)) : wanted
            if x > 0, x + size.width > width { (x, y, height) = (0, y + height + lineSpacing, 0) }
            places.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            (x, height, widest) = (x + size.width + spacing, max(height, size.height), max(widest, x + size.width))
        }
        return (places, CGSize(width: widest, height: y + height))
    }
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { places(proposal.width ?? .infinity, subviews).size }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (view, place) in zip(subviews, places(bounds.width, subviews).places) { view.place(at: CGPoint(x: bounds.minX + place.minX, y: bounds.minY + place.minY), proposal: ProposedViewSize(place.size)) }
    }
}

extension View {
    /** For an icon in a heading: more to tap than what is seen, without moving the rest. */
    func easyToTap() -> some View { frame(minWidth: 44, minHeight: 36).contentShape(Rectangle()).padding(.horizontal, -9) }
}

struct CheckButton: View {
    @Environment(\.tones) private var tones
    /** Of the text next to it. */
    var style = Font.TextStyle.body
    let task: Task
    let done: Bool
    let toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            Image(systemName: done ? "checkmark.circle.fill" : "circle")
                .contentTransition(.symbolEffect(.replace))
                .font(.title2.weight(task.priority < 4 ? .bold : .regular)).foregroundStyle(tones.priority(task.priority))
                .frame(minWidth: 32, minHeight: 32).contentShape(Rectangle().inset(by: -6))
        }
        .buttonStyle(.plain).besideText(style).sensoryFeedback(.success, trigger: done) { !$0 && $1 }
        .accessibilityLabel("\(done ? "Reopen" : "Complete") \(task.name)").accessibilityValue(task.priority < 4 ? "Priority: \(priorityNames[task.priority])" : "")
    }
}

/** Tasks that can be put in another order, if that is how they are sorted. */
struct TaskRows: View {
    @Environment(Space.self) private var space
    let tasks: [Task]
    var showProject = true
    var showDate = true
    var canMove = false
    /** Instead of saving the order of the tasks themselves. */
    var onOrder: (([String]) -> Void)?
    var isGrouped = false

    @State private var around = Around()

    private var folding: Folding { .shared }
    private func shows(_ task: Task) -> Bool { folding.shows(task, space.state.settings, inProject: !showProject || isGrouped) }

    private struct Row: Identifiable {
        let task: Task
        let level: Int
        var id: String { task.id }
    }
    private func rows(_ tasks: [Task], _ level: Int = 0) -> [Row] {
        tasks.flatMap { task in [Row(task: task, level: level)] + (shows(task) ? rows(space.state.subtasks(of: task.id).filter { !$0.isDone }, level + 1) : []) }
    }

    var body: some View {
        let rows = rows(tasks), top = Set(tasks.map(\.id)), around = around.with(rows.map(\.id))
        ForEach(rows) { row in
            TaskRow(
                task: row.task, showProject: showProject && row.level == 0, showDate: showDate || row.level > 0, isGrouped: isGrouped, level: row.level,
                unfolded: Binding(get: { shows(row.task) }, set: { folding.set(row.task, $0) })
            )
            .environment(\.around, around).moveDisabled(row.level > 0)
        }
            .onMove(perform: canMove ? { from, to in
                // Those below a task come along with it.
                var ids = rows.map(\.id)
                ids.move(fromOffsets: from, toOffset: to)
                ids = ids.filter(top.contains)
                if let onOrder { onOrder(ids) } else { space.reorder(ids) }
            } : nil)
    }
}

/** Mentions tasks that are left out, so that those are never a surprise. */
struct WaitingHint: View {
    @Environment(Space.self) private var space
    let count: Int
    let page: Page
    var project: Project?
    /** Left out as they are for someone else. */
    var others = 0

    var body: some View {
        if count > 0 { hint(\.waiting) { Label("\(count) waiting", image: waitIcon) } }
        if others > 0 { hint(\.others) { Label("\(others) for others", systemImage: "person.2") } }
    }

    private func hint(_ path: WritableKeyPath<ViewOptions, Bool>, @ViewBuilder label: () -> some View) -> some View {
        Button {
            var view = space.state.options(page, project)
            view[keyPath: path] = true
            space.changeView(page, view, project)
        } label: { label() }
        .type(.footnote).foregroundStyle(.secondary).listRowSeparator(.hidden)
    }
}

/** How to sort and group a page. */
struct ViewMenu: View {
    @Environment(Space.self) private var space
    let page: Page
    var project: Project?

    var body: some View {
        let view = space.state.options(page, project)
        func binding<T>(_ path: WritableKeyPath<ViewOptions, T>) -> Binding<T> {
            Binding(get: { view[keyPath: path] }, set: { value in
                var next = view
                next[keyPath: path] = value
                space.changeView(page, next, project)
            })
        }
        // Or a list that misses something is a riddle.
        return Menu(view == page.usual ? "View" : "View (changed)", systemImage: "slider.horizontal.3") {
            Picker("Sort by", selection: binding(\.sort)) { ForEach(page.sorts, id: \.self) { Text($0.title) } }.pickerStyle(.menu)
            if !page.groups.isEmpty { Picker("Group by", selection: binding(\.group)) { ForEach(page.groups, id: \.self) { Text($0.title) } }.pickerStyle(.menu) }
            if page != .waiting, space.state.settings.uses(.waiting) || view.waiting || !space.state.waitingTasks.isEmpty { Toggle("Show waiting tasks", isOn: binding(\.waiting)) }
            if page == .today || page == .upcoming, !view.others || space.state.data.members.values.contains(where: { $0.count > 1 }) { Toggle("Show tasks of others", isOn: binding(\.others)) }
            if page == .project {
                Toggle("Show completed tasks", isOn: binding(\.completed))
                if view.completed, project?.isBoard != true, view.group == .section {
                    Picker("Completed tasks", selection: Binding(get: { space.state.settings.completedIn }, set: { space.updateSettings(["completed_in": .string($0)]) })) {
                        Text("In their section").tag("section")
                        Text("Below everything").tag("below")
                    }
                    .pickerStyle(.menu)
                }
            }
            if view != page.usual { Button("Back to the usual view") { space.changeView(page, page.usual, project) } }
        }
    }
}

struct PriorityMenu: View {
    let value: Int
    var showsValue = false
    let pick: (Int) -> Void

    var body: some View {
        // A picker on its own ignores the size of the buttons around it.
        Menu {
            Picker("Priority", selection: Binding(get: { value }, set: { pick($0) })) { ForEach(1...4, id: \.self) { Text(priorityNames[$0]) } }
        } label: { Label(showsValue && value < 4 ? priorityNames[value] : "Priority", systemImage: showsValue && value < 4 ? "flag.fill" : "flag") }
    }
}

/** An hourglass like on the website. Apple only has one that is filled, which stands out between the others. */
let waitIcon = "hourglass.outline"
extension Image {
    /** One of Apple's, or our own. */
    init(icon: String) { if icon == waitIcon { self.init(icon) } else { self.init(systemName: icon) } }
}

/** The same hourglass as a drawing. In the details of a task, the image can get a black background. */
struct WaitMark: View {
    @ScaledMetric(relativeTo: .body) private var size = 18

    var body: some View {
        Path { path in
            let at = { (x: CGFloat, y: CGFloat) in CGPoint(x: x * size / 24, y: y * size / 24) }
            for y in [CGFloat(3), 21] { path.move(to: at(5, y)); path.addLine(to: at(19, y)) }
            for y in [CGFloat(3), 21] { path.addLines([at(7, y), at(7, y + (y == 3 ? 4 : -4)), at(12, 12), at(17, y + (y == 3 ? 4 : -4)), at(17, y)]) }
        }
        .stroke(style: StrokeStyle(lineWidth: size / 13, lineCap: .round, lineJoin: .round)).frame(width: size, height: size)
    }
}

/** The color of a project, or that it's the inbox. */
struct ProjectMark: View {
    @Environment(Space.self) private var space
    let project: Project?

    var body: some View {
        if let emoji = space.state.look(of: project?.id)?.emoji { Text(emoji) } else if project?.isInbox == true { Image(systemName: "tray").foregroundStyle(.secondary) }
        else { Circle().fill(Color(rgb: projectColor(project?.color ?? "gray"))).frame(width: 11, height: 11) }
    }
}

// Dates are text, except for what the system shows.

let gregorian = Calendar(identifier: .gregorian)
extension Overview {
    /** For choosing a day, with the first day of the week that they want. */
    var calendar: Calendar {
        var calendar = gregorian
        // Where Sunday is the first.
        calendar.firstWeekday = (settings.weekStart + 1) % 7 + 1
        return calendar
    }
}
func toDate(_ day: String, _ time: String? = nil) -> Date {
    let parts = (day.split(separator: "-") + (time ?? "12:00").split(separator: ":")).compactMap { Int($0) }
    guard parts.count == 5 else { return Date() }
    return gregorian.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: parts[3], minute: parts[4])) ?? Date()
}
func day(_ date: String, plus days: Int) -> String { localDate(gregorian.date(byAdding: .day, value: days, to: toDate(date))!) }
func moment(_ ms: Int64) -> String { Date(timeIntervalSince1970: Double(ms) / 1000).formatted(inGregorian(.init(date: .abbreviated, time: .shortened))) }
/** Days are in this calendar everywhere, whichever one the device has. */
private func inGregorian(_ style: Date.FormatStyle) -> Date.FormatStyle {
    var style = style
    style.calendar = gregorian
    return style
}
func show(_ day: String, _ style: Date.FormatStyle) -> String { toDate(day).formatted(inGregorian(style)) }
