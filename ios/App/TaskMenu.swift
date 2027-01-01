// What can be done with a task, or with several at once.

import SwiftUI
import WobboCore

/** The tasks that are selected. Those with an open menu or sheet stay selected until that is done. */
@MainActor @Observable
final class Selection {
    private(set) var ids = Set<String>()
    var isOn: Bool { !ids.isEmpty }
    func toggle(_ id: String) { if ids.remove(id) == nil { ids.insert(id) } }
    func clear() { ids = [] }
}

/** To choose something for tasks. */
enum TaskSheet: String, Identifiable {
    case date, wait, labels, turns, template
    var id: String { rawValue }
}

private struct TaskSheets: ViewModifier {
    @Environment(Space.self) private var space
    @Binding var sheet: TaskSheet?
    let tasks: [Task]
    let done: () -> Void

    func body(content: Content) -> some View {
        content.sheet(item: $sheet) { sheet in
            let tasks = tasks.compactMap { space.state.task($0.id) }
            if let task = tasks.first {
                switch sheet {
                case .date: DateSheet(schedule: common(tasks)) { schedule($0) }
                case .wait: WaitSheet(tasks: tasks, done: done)
                case .labels: LabelSheet(tasks: tasks, done: done)
                case .turns: TurnsSheet(task: task)
                case .template: if let project = space.state.project(task.projectId) { SaveTemplateSheet(project: project, task: task) }
                }
            }
        }
    }

    /** What they have in common. */
    private func common(_ tasks: [Task]) -> Schedule {
        func same<T: Hashable>(_ value: (Task) -> T?) -> T? { Set(tasks.map(value)).count == 1 ? value(tasks[0]) : nil }
        return Schedule(dueDate: same(\.dueDate), dueTime: same(\.dueTime), recurrence: same(\.recurrence))
    }

    private func schedule(_ schedule: Schedule) {
        let tasks = tasks.compactMap { space.state.task($0.id) }
        if tasks.count < 2 || schedule.dueDate == nil { space.setSchedule(tasks, schedule) } else {
            // Times and repeats that differ stay as they are, unless there are new ones.
            let before = common(tasks)
            space.update(tasks, done: "moved to \(inText(schedule.dueDate!, today: space.state.today))", schedule.fields.filter { $0.key == "due_date" || before.fields[$0.key] != $0.value })
        }
        done()
    }
}
extension View {
    func sheets(_ sheet: Binding<TaskSheet?>, for tasks: [Task], done: @escaping () -> Void = {}) -> some View { modifier(TaskSheets(sheet: sheet, tasks: tasks, done: done)) }
}

/** Every project and section to move to. */
struct PlaceMenu: View {
    @Environment(Space.self) private var space
    /** Where it is now, to show which one that is. */
    var projectId: String?
    var sectionId: String?
    let pick: (_ projectId: String, _ sectionId: String?) -> Void

    var body: some View {
        let state = space.state
        ForEach(state.activeProjects) { project in
            let sections = state.sections(of: project.id)
            let isHere = project.id == projectId
            if sections.isEmpty { button(project.name, isHere) { pick(project.id, nil) } } else {
                Menu {
                    button("No section", isHere && sectionId == nil) { pick(project.id, nil) }
                    ForEach(sections) { section in button(section.name, section.id == sectionId) { pick(project.id, section.id) } }
                } label: { if isHere { Label(project.name, systemImage: "checkmark") } else { Text(project.name) } }
            }
        }
    }

    @ViewBuilder private func button(_ name: String, _ isHere: Bool, _ action: @escaping () -> Void) -> some View {
        if isHere { Button(name, systemImage: "checkmark", action: action) } else { Button(name, action: action) }
    }
}

/** Who does it, or who take turns. */
struct PersonMenu: View {
    @Environment(Space.self) private var space
    let task: Task
    let ask: (TaskSheet) -> Void

    var body: some View {
        let state = space.state, members = state.members(of: task.projectId), next = nextTurn(task, members: members)
        Button("Nobody") { space.update(task, ["assignee_id": nil]) }
        ForEach(members) { member in Button(member.name, systemImage: member.id == task.assigneeId ? "checkmark" : "person") { space.update(task, ["assignee_id": .string(member.id)]) } }
        if next != nil { Button(task.assigneeId == state.me ? "Skip my turn" : "Skip this turn", systemImage: "arrow.right") { space.skipTurn(task) } }
        if next != nil || state.settings.uses(.chores) { Button("Take turns", systemImage: "arrow.triangle.2.circlepath") { ask(.turns) } }
    }
}

/** Everything that isn't in reach already. */
struct TaskMenuItems: View {
    @Environment(Space.self) private var space
    @Environment(\.add) private var add
    let task: Task
    let ask: (TaskSheet) -> Void
    /** What was deleted can't be shown anymore. */
    var deleted: () -> Void = {}

    var body: some View {
        let state = space.state, place = state.project(task.projectId), view = state.options(.project, place)
        if task.recurrence != nil, !task.isDone { Button("Complete for good", systemImage: "checkmark.circle") { space.completeForever(task) } }
        if state.isShared(task.projectId) { Menu("Assign to", systemImage: "person") { PersonMenu(task: task, ask: ask) } }
        if !task.isDone, state.settings.uses(.waiting) || state.isWaiting(task) { Button { ask(.wait) } label: { Label("Wait until", image: waitIcon) } }
        Menu("Move to", systemImage: "arrow.right.square") { PlaceMenu { space.move(task, to: $0, section: $1) } }
        // Only where the order is their own.
        if !task.isDone, task.parentId != nil || (view.sort == .manual && [.section, .none].contains(view.group)) {
            Button("Add task above", systemImage: "plus") { add(NewTask(projectId: task.projectId, sectionId: task.sectionId, parentId: task.parentId, before: task.id)) }
        }
        Button("Duplicate", systemImage: "plus.square.on.square") { _ = withAnimation { space.duplicate(task) } }
        if task.parentId != nil { Button("Make a task of its own", systemImage: "arrow.turn.left.up") { space.update(task, ["parent_id": nil]) } }
        Button("Copy link", systemImage: "link") {
            UIPasteboard.general.string = "\(space.account.server)/today?task=\(task.id)"
            space.tell("Link copied")
        }
        if state.settings.uses(.templates) { Button("Save as template", systemImage: "square.and.arrow.down") { ask(.template) } }
        Divider()
        Button("Delete", systemImage: "trash", role: .destructive) {
            withAnimation { space.delete([task]) }
            deleted()
        }
    }
}

/** What can be done with the selected tasks. */
private struct SelectionBar: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    let selection: Selection
    @State private var sheet: TaskSheet?

    private var tasks: [Task] { space.state.data.tasks.filter { selection.ids.contains($0.id) } }

    var body: some View {
        let state = space.state, tasks = tasks, projects = Set(tasks.map(\.projectId))
        HStack(spacing: 0) {
            Button("Clear selection", systemImage: "xmark") { selection.clear() }.frame(width: 44)
            Text("\(tasks.count)").type(.headline).monospacedDigit().frame(maxWidth: .infinity, alignment: .leading).accessibilityLabel("\(tasks.count) selected")
            Button("Complete", systemImage: "checkmark") { finish { space.complete(tasks) } }.frame(width: 44)
            Button("Date", systemImage: "calendar") { sheet = .date }.frame(width: 44)
            Menu("Priority", systemImage: "flag") { ForEach(1...4, id: \.self) { level in Button(priorityNames[level]) { finish { space.update(tasks, done: "changed", ["priority": JSON(level)]) } } } }.frame(width: 44)
            Menu("Move to", systemImage: "arrow.right.square") { PlaceMenu { project, section in finish { space.move(tasks, to: project, section: section) } } }.frame(width: 44)
            Menu("More", systemImage: "ellipsis") {
                Button("Labels", systemImage: "tag") { sheet = .labels }
                if state.settings.uses(.waiting) { Button { sheet = .wait } label: { Label("Wait until", image: waitIcon) } }
                if projects.count == 1, state.isShared(projects.first!) {
                    Menu("Assign to", systemImage: "person") {
                        Button("Nobody") { finish { space.update(tasks, done: "changed", ["assignee_id": nil]) } }
                        ForEach(state.members(of: projects.first!)) { member in Button(member.name) { finish { space.update(tasks, done: "assigned to \(member.name)", ["assignee_id": .string(member.id)]) } } }
                    }
                }
                Button("Delete", systemImage: "trash", role: .destructive) { finish { space.delete(tasks) } }
            }
            .frame(width: 44)
        }
        .labelStyle(.iconOnly).type(.title3).foregroundStyle(tones.text).frame(height: 54).padding(.horizontal, 8)
        .background(tones.raised, in: .rect(cornerRadius: 27)).overlay { RoundedRectangle(cornerRadius: 27).strokeBorder(tones.line, lineWidth: 1) }.shadow(color: .black.opacity(0.12), radius: 10, y: 3)
        .padding(.horizontal, 16).padding(.bottom, 6)
        .sheets($sheet, for: tasks) { selection.clear() }
        // Others may have completed or deleted them meanwhile.
        .onChange(of: tasks.isEmpty) { if tasks.isEmpty { selection.clear() } }
    }

    private func finish(_ action: () -> Void) {
        withAnimation { action() }
        selection.clear()
    }
}

/** Makes room for the bar while tasks are selected. */
private struct Selects: ViewModifier {
    @Environment(Selection.self) private var selection: Selection?

    func body(content: Content) -> some View {
        let isOn = selection?.isOn == true
        content
            .safeAreaInset(edge: .bottom) { if isOn, let selection { SelectionBar(selection: selection).transition(.move(edge: .bottom).combined(with: .opacity)) } }
            .toolbar(isOn ? .hidden : .automatic, for: .tabBar).animation(.snappy, value: isOn)
    }
}
extension View {
    func selects() -> some View { modifier(Selects()) }
}
