import SwiftUI
import WobboCore

/** Tells a section that is held from a task. */
private let sectionMark = "section:"

/** A project as columns next to each other. A task that is held can go to another one. */
struct BoardView: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    let project: Project
    let view: ViewOptions
    /** Those to show. */
    let tasks: [Task]
    /** How many are left out, as they wait. */
    let hidden: Int
    let addSection: () -> Void
    let sectionMenu: (ProjectSection) -> AnyView

    fileprivate struct Column: Identifiable {
        let id: String
        let title: String
        var section: ProjectSection?
        let tasks: [Task]
        var done: [Task] = []
        /** What a task gets by going there, if that is possible. */
        let input: Fields?
    }

    private func columns(_ done: [Task]) -> [Column] {
        let state = space.state
        guard view.group == .section else { return state.groups(tasks, view, project, all: true).map { Column(id: $0.id, title: $0.title, tasks: $0.tasks, input: $0.input ?? (view.group == .none ? [:] : nil)) } }
        let sections = state.sections(of: project.id), sorted = state.sorted(tasks, view)
        let bare = sorted.filter { task in !sections.contains { $0.id == task.sectionId } }
        return (bare.isEmpty && !sections.isEmpty ? [] : [Column(id: "none", title: "No section", tasks: bare, done: done.filter { task in !sections.contains { $0.id == task.sectionId } }, input: ["section_id": nil])])
            + sections.map { section in Column(id: section.id, title: section.name, section: section, tasks: sorted.filter { $0.sectionId == section.id }, done: done.filter { $0.sectionId == section.id }, input: ["section_id": .string(section.id)]) }
    }

    var body: some View {
        // The same board either way, as another one gets space above it.
        CompletedTasks(projectId: project.id, isNeeded: view.completed) { done, _, _ in board(columns(view.completed ? done ?? [] : [])) }
        if hidden > 0 { HStack { WaitingHint(count: hidden, page: .project, project: project) }.buttonStyle(.borderless).padding(.horizontal, 20).padding(.top, 6) }
    }

    private func board(_ columns: [Column]) -> some View {
        GeometryReader { area in
            let width = min(area.size.width * 0.86, 340)
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: 10) {
                    ForEach(columns) { column in
                        BoardColumn(project: project, column: column, sorted: view.sort == .manual && [.section, .none].contains(view.group), menu: column.section.map(sectionMenu)).frame(width: width)
                    }
                    if view.group == .section { Button("Add section", systemImage: "plus", action: addSection).type(.subheadline).padding(14).frame(width: width * 0.6, alignment: .leading) }
                }
                .scrollTargetLayout().padding(.vertical, 10)
            }
            .scrollTargetBehavior(.viewAligned).contentMargins(.horizontal, 12, for: .scrollContent).scrollIndicators(.hidden)
        }
    }
}

private struct BoardColumn: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.theme) private var theme
    @Environment(\.add) private var add
    let project: Project
    let column: BoardView.Column
    /** Whether the order is by hand. */
    let sorted: Bool
    let menu: AnyView?
    /** The card that something is held above, or empty for the end. */
    @State private var target: String?
    @State private var around = Around()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 16) {
                if let section = column.section { title.draggable(sectionMark + section.id) { Text(section.name).type(.headline).padding(12).background(tones.raised).foregroundStyle(tones.text) }.accessibilityHint("Hold and drag to move the section") } else { title }
                menu
                if let input = column.input {
                    Button {
                        var new = NewTask(projectId: project.id, sectionId: column.section?.id, dueDate: input["due_date"]?.text, assigneeId: input["assignee_id"]?.text)
                        if case .int(let level)? = input["priority"] { new.priority = Int(level) }
                        add(new)
                    } label: { Label("Add task to \(column.title)", systemImage: "plus").easyToTap() }.labelStyle(.iconOnly)
                }
            }
            .padding(.horizontal, 14).frame(minHeight: 46).accessibilityElement(children: .contain)
            ScrollView {
                LazyVStack(spacing: 8) {
                    ForEach(column.tasks) { task in
                        card(task).overlay(alignment: .top) { if target == task.id, sorted { Capsule().fill(tones.accent).frame(height: 3).offset(y: -6) } }
                            .draggable(task.id) { Text(task.name).type(.body).padding(12).frame(width: 260, alignment: .leading).background(tones.raised).foregroundStyle(tones.text) }
                            .dropDestination(for: String.self) { ids, _ in drop(ids, before: task.id) } isTargeted: { aim(task.id, $0) }
                    }
                    DoneRows(tasks: column.done).padding(.horizontal, 10)
                    // Anywhere below goes to the end.
                    Capsule().fill(target == "" ? tones.accent : .clear).frame(height: 3).padding(.bottom, 60)
                }
                .padding(.horizontal, 8).padding(.top, 6).environment(\.around, around.with(column.tasks.map(\.id)))
            }
            .scrollIndicators(.hidden)
        }
        .background(tones.hover.opacity(0.6), in: .rect(cornerRadius: 14 * theme.round))
        .contentShape(Rectangle()).dropDestination(for: String.self) { ids, _ in drop(ids, before: nil) } isTargeted: { aim("", $0) }
    }

    private var title: some View {
        HStack(spacing: 16) {
            Text(column.title.isEmpty ? "Tasks" : column.title).type(.headline).lineLimit(2).accessibilityAddTraits(.isHeader)
            Text("\(column.tasks.count)").type(.subheadline).foregroundStyle(.secondary)
            Spacer(minLength: 0)
        }
        .frame(minHeight: 46).contentShape(Rectangle())
    }

    /** A section takes the place of the one that it's let go on. */
    private func dropSection(_ id: String) -> Bool {
        let all = space.state.sections(of: project.id).map(\.id)
        guard let from = all.firstIndex(of: id), let to = column.section.flatMap({ all.firstIndex(of: $0.id) }), from != to else { return false }
        withAnimation { space.moveSection(id, before: from > to ? all[to] : to + 1 < all.count ? all[to + 1] : nil, in: project.id) }
        return true
    }

    private func card(_ task: Task) -> some View {
        let shape = RoundedRectangle(cornerRadius: 12 * theme.round)
        return TaskRow(task: task, showProject: false, isCard: true).padding(.horizontal, 10).padding(.vertical, theme.rowPadding + 3)
            .background((theme.tasks?.background) ?? tones.raised, in: shape).overlay { shape.strokeBorder(tones.line, lineWidth: 1) }
    }

    private func aim(_ id: String, _ on: Bool) { if on, column.input != nil { target = id } else if target == id { target = nil } }

    private func drop(_ ids: [String], before other: String?) -> Bool {
        target = nil
        if let mark = ids.first, mark.hasPrefix(sectionMark) { return dropSection(String(mark.dropFirst(sectionMark.count))) }
        // Something from another app can be text too.
        guard let input = column.input, let id = ids.first, space.state.task(id)?.projectId == project.id else { return false }
        if id != other { withAnimation { space.place(id, input, before: other, in: column.tasks, sorted: sorted) } }
        return true
    }
}
