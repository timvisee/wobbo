// Tasks in groups, and the way from one task to the next.

import SwiftUI
import WobboCore

struct TaskGroup: Identifiable {
    let id: String
    var header: AnyView?
    let tasks: [Task]
    var showDate = true
    /** Or only the header. */
    var isShown = true
    /** Show this many at first. */
    var most = Int.max
    /** Completed ones, which stay below. */
    var done: [Task] = []
    /** Whether tasks can be put in order here. */
    var sorted = false
    /** What a task gets by going here, if that is possible. */
    var input: Fields?
    /** Instead of saving the order of the tasks themselves. */
    var onOrder: (([String]) -> Void)?
}

/** Groups below each other. These are rows of one list, as a task can't be dragged out of a section of it. */
struct TaskGroups: View {
    @Environment(Space.self) private var space
    let groups: [TaskGroup]
    var showProject = true
    /** Those that someone wants to see all of. */
    @State private var whole = Set<String>()
    /** How many completed ones to show in a group. */
    @State private var done: [String: Int] = [:]
    @State private var around = Around()

    private enum Kind { case head, task(Task, Int), more(Int), done(Task), moreDone(Int) }
    private struct Row: Identifiable {
        let id: String
        let group: TaskGroup
        let kind: Kind
        /** A task that isn't below another one. */
        var top: Task? { if case .task(let task, 0) = kind { task } else { nil } }
        var isHead: Bool { if case .head = kind { true } else { false } }
    }

    private var folding: Folding { .shared }
    private func shows(_ task: Task) -> Bool { folding.shows(task, space.state.settings, inProject: !showProject) }

    private var rows: [Row] {
        let state = space.state
        var seen = Set<String>()
        func add(_ tasks: [Task], _ level: Int, _ group: TaskGroup, to rows: inout [Row]) {
            for task in tasks {
                // With more than one label, a task is in more than one group.
                rows.append(Row(id: seen.insert(task.id).inserted ? task.id : "\(group.id) \(task.id) \(rows.count)", group: group, kind: .task(task, level)))
                if level < maxLevels, shows(task) { add(state.subtasks(of: task.id).filter { !$0.isDone }, level + 1, group, to: &rows) }
            }
        }
        var rows: [Row] = []
        for group in groups {
            if group.header != nil { rows.append(Row(id: TaskGroups.head(group.id), group: group, kind: .head)) }
            guard group.isShown else { continue }
            // One more takes the same space.
            let count = whole.contains(group.id) || group.tasks.count - 1 <= group.most ? group.tasks.count : group.most
            add(Array(group.tasks.prefix(count)), 0, group, to: &rows)
            if count < group.tasks.count { rows.append(Row(id: "more \(group.id)", group: group, kind: .more(group.tasks.count - count))) }
            // The last few are usually enough. Each is a row, or moving a task below them goes wrong.
            let shown = done[group.id] ?? 5
            rows += group.done.prefix(shown).map { Row(id: "done \($0.id)", group: group, kind: .done($0)) }
            if group.done.count > shown { rows.append(Row(id: "more done \(group.id)", group: group, kind: .moreDone(group.done.count - shown))) }
        }
        return rows
    }

    /** To scroll to. */
    static func head(_ id: String) -> String { "head \(id)" }

    var body: some View {
        let rows = rows, shown = rows.compactMap { if case .task(let task, _) = $0.kind { task.id } else { nil } }, around = around.with(shown)
        ForEach(rows) { row in
            switch row.kind {
            case .head: row.group.header.padding(.top, row.id == rows.first?.id ? 0 : 8).padding(.bottom, 0).accessibilityAddTraits(.isHeader).listRowSeparator(.hidden).moveDisabled(true)
            case .task(let task, let level):
                TaskRow(
                    task: task, showProject: showProject && level == 0, showDate: row.group.showDate || level > 0, level: level,
                    unfolded: Binding(get: { shows(task) }, set: { folding.set(task, $0) })
                )
                .environment(\.around, around).moveDisabled(level > 0 || row.group.input == nil)
            case .more(let count): Button("Show \(count) more") { _ = withAnimation { whole.insert(row.group.id) } }.type(.footnote).foregroundStyle(.tint).buttonStyle(.borderless).listRowSeparator(.hidden).moveDisabled(true)
            case .done(let task): CompletedRow(task: task, others: row.group.done, showProject: false).moveDisabled(true)
            case .moreDone(let count):
                Button("Show \(min(50, count)) more completed") { withAnimation { done[row.group.id, default: 5] += 50 } }.type(.footnote).foregroundStyle(.secondary).buttonStyle(.borderless).listRowSeparator(.hidden).moveDisabled(true)
            }
        }
        .onMove(perform: groups.contains { $0.input != nil } ? { move(rows, $0, $1) } : nil)
    }

    private func move(_ rows: [Row], _ from: IndexSet, _ to: Int) {
        guard let index = from.first, let task = rows[index].top else { return }
        var after = rows
        after.move(fromOffsets: [index], toOffset: to)
        guard let at = after.firstIndex(where: { $0.id == rows[index].id }) else { return }
        // Above everything, when that isn't a group by itself.
        guard let group = after[..<at].last(where: { $0.isHead })?.group ?? groups.first(where: { $0.header == nil }), let input = group.input else { return }
        // Within a group only the order changes. A flexible task is shown today with an earlier date, for one.
        let isHere = group.tasks.contains { $0.id == task.id }
        let next = after[(at + 1)...].prefix { !$0.isHead }.compactMap(\.top).first { task in group.tasks.contains { $0.id == task.id } }
        // Those that aren't shown yet come after the ones that are.
        let hidden = group.isShown ? whole.contains(group.id) ? nil : group.tasks.dropFirst(group.most).first { $0.id != task.id } : nil
        if let onOrder = group.onOrder {
            var ids = group.tasks.map(\.id).filter { $0 != task.id }
            ids.insert(task.id, at: next.flatMap { ids.firstIndex(of: $0.id) } ?? ids.count)
            return onOrder(ids)
        }
        space.place(task.id, isHere ? [:] : input, before: (next ?? hidden)?.id, in: group.tasks, sorted: group.sorted)
    }
}

extension EnvironmentValues {
    /** The tasks that are shown around this one, in order. */
    @Entry var around = Around()
    /** Shows something instead of the current page. */
    @Entry var replace = Act<Route>()
}

/** The same one for as long as the list is there, see `Act`. */
@MainActor final class Around {
    private(set) var ids: [String] = []
    nonisolated init() {}
    func with(_ ids: [String]) -> Self {
        self.ids = ids
        return self
    }
}

/** Remembers the list that a task was opened from, to go to the next one. */
@MainActor enum Trail {
    private static var lists: [String: [String]] = [:]

    static func open(_ id: String, from list: [String]) { lists[id] = list }
    /** The one before or after, that is still there. */
    static func neighbor(of id: String, _ step: Int, _ state: Overview) -> String? {
        guard let list = lists[id], let at = list.firstIndex(of: id) else { return nil }
        let others = step > 0 ? Array(list[(at + 1)...]) : list[..<at].reversed()
        return others.first { state.task($0)?.isDone == false }
    }
    static func go(from id: String, to other: String) { lists[other] = lists[id] }
}

/** Find a project or section. */
struct PlaceSheet: View {
    @Environment(\.tones) private var tones
    @Environment(\.dismiss) private var dismiss
    @Environment(Space.self) private var space
    /** Where it is now. */
    var projectId: String?
    var sectionId: String?
    let pick: (_ projectId: String, _ sectionId: String?) -> Void
    @State private var text = ""

    private struct Place: Identifiable {
        let project: Project
        let section: ProjectSection?
        var id: String { section?.id ?? project.id }
    }

    var body: some View {
        let places = places, found = found(places)
        NavigationStack {
            PageForm {
                ForEach(found) { place in
                    Button { finish(place) } label: {
                        HStack(spacing: 12) {
                            if place.section == nil { ProjectMark(project: place.project).frame(width: 24).accessibilityHidden(true) } else { Text("/").accessibilityHidden(true).foregroundStyle(tones.muted).frame(width: 24).padding(.leading, text.isEmpty ? 22 : 0) }
                            Text(place.section?.name ?? place.project.name).foregroundStyle(tones.text)
                            if !text.isEmpty, place.section != nil { Text(place.project.name).type(.footnote).foregroundStyle(tones.muted) }
                            Spacer(minLength: 0)
                            if place.project.id == projectId, place.section?.id == sectionId { Image(systemName: "checkmark").foregroundStyle(.tint) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityAddTraits(place.project.id == projectId && place.section?.id == sectionId ? .isSelected : [])
                }
            }
            .overlay { if found.isEmpty { Nothing(title: "Nothing found", mood: .puzzled, text: "No project or section has that in its name.") } }
            .modifier(Finds(text: $text, isOn: places.count > 8) { if !text.isEmpty, let first = found.first { finish(first) } })
            .navigationTitle("Project").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .presentationDetents(places.count > 8 ? [.large] : [.medium, .large])
    }

    /** Mostly this is to move to another section, so where it is now comes first. */
    private var places: [Place] {
        let state = space.state, projects = state.activeProjects
        return (projects.filter { $0.id == projectId } + projects.filter { $0.id != projectId }).flatMap { project in [Place(project: project, section: nil)] + state.sections(of: project.id).map { Place(project: project, section: $0) } }
    }
    /** The one with just that name is most likely. */
    private func found(_ places: [Place]) -> [Place] {
        let words = wordsOf(text), wanted = fold(text.trimmingCharacters(in: .whitespaces))
        if words.isEmpty { return places }
        let all = places.filter { place in
            let name = fold("\(place.project.name) \(place.section?.name ?? "")")
            return words.allSatisfy { name.contains($0) }
        }
        func isSame(_ place: Place) -> Bool { fold(place.section?.name ?? place.project.name) == wanted }
        return all.filter(isSame) + all.filter { !isSame($0) }
    }
    private func finish(_ place: Place) {
        dismiss()
        pick(place.project.id, place.section?.id)
    }

    private struct Finds: ViewModifier {
        @Binding var text: String
        let isOn: Bool
        let submit: () -> Void
        func body(content: Content) -> some View {
            if isOn { content.searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find a project or section").autocorrectionDisabled().onSubmit(of: .search, submit) } else { content }
        }
    }
}
