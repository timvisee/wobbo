import SwiftUI
import WobboCore

struct ProjectView: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    let id: String

    var body: some View {
        if let project = space.state.project(id) { ProjectPage(project: project).environment(\.tones, tones.tinted(space.state.look(of: id)?.tint)) }
        else { ContentUnavailableView("This project isn’t here", systemImage: "questionmark.circle", description: Text("It was deleted, or you have no access to it.")) }
    }
}

private struct ProjectPage: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.add) private var add
    @Environment(\.open) private var open
    @Environment(\.tones) private var tones
    let project: Project
    @State private var editing = false
    @State private var styling = false
    @State private var sharing = false
    @State private var saving = false
    @State private var using: TemplateUse?
    @State private var leaving = false
    @State private var deleting = false
    @State private var naming = false
    /** The section to rename, or a new one. */
    @State private var section: ProjectSection?
    @State private var name = ""
    @State private var removing: ProjectSection?
    /** The section that a new one comes in front of. */
    @State private var above: ProjectSection?
    @State private var showsArchived = false
    private var folding: Folding { .shared }

    var body: some View {
        let state = space.state
        page
        .animation(.default, value: state.data.tasks)
        .refreshable { await space.synchronize() }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(project.isBoard || state.look(of: project.id)?.hasHeader == true ? .inline : .automatic)
        .toolbar {
            ToolbarItemGroup(placement: .secondaryAction) { actions }
        }
        .adds(NewTask(projectId: project.id))
        .sheet(isPresented: $editing) { ProjectSheet(project: project) }
        .sheet(isPresented: $styling) { LookSheet(project: project) }
        .sheet(isPresented: $sharing) { ShareSheet(id: project.id) }
        .sheet(isPresented: $saving) { SaveTemplateSheet(project: project) }
        .sheet(item: $using) { UseTemplateSheet(use: $0) }
        .sheet(isPresented: $showsArchived) { ArchivedSections(project: project) { open(.task($0)) } }
        .alert("Leave “\(project.name)”?", isPresented: $leaving) {
            Button("Leave project", role: .destructive) {
                leave { space.removeMember(project, state.me) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Someone has to add you again to get it back.") }
        .alert("Delete “\(project.name)”?", isPresented: $deleting) {
            Button("Delete project", role: .destructive) {
                leave { space.delete(project) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text("This deletes all of its tasks too\(space.state.isShared(project.id) ? ", for everyone in it" : "").") }
        .alert("Delete “\(removing?.name ?? "")”?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { section in
            Button("Delete section", role: .destructive) { space.delete(section) }
            Button("Cancel", role: .cancel) {}
        } message: { Text(aboutDeleting($0, space.state)) }
        .alert(section == nil ? "Add section" : "Rename section", isPresented: $naming) {
            TextField("Name", text: $name)
            Button("Cancel", role: .cancel) {}
            Button("Save") {
                let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !name.isEmpty else { return }
                if let section { space.rename(section, to: name) } else { space.addSection(to: project.id, name: name, before: above?.id) }
            }
        }
    }

    @ViewBuilder private var page: some View {
        let state = space.state, view = state.options(.project, project)
        let all = state.data.tasks.filter { $0.projectId == project.id && $0.parentId == nil && !state.isPutAway($0) }
        let open = all.filter { !$0.isDone }
        let shown = view.waiting ? open : open.filter { !state.isWaiting($0) }
        let sections = state.sections(of: project.id)
        Group {
            if project.isBoard {
                VStack(spacing: 0) {
                    // What scrolls right below the bar gets space for it, which a board already has.
                    Color.clear.frame(height: 1)
                    if let look = state.look(of: project.id), look.hasHeader { LookHeader(look: look, project: project).frame(height: 84) }
                    if project.archived { ArchivedNote(project: project).padding(.horizontal, 16).padding(.top, 8) }
                    TemplateBanner(project: project).padding(.horizontal, 12).padding(.top, 8)
                    DoubleBanner(project: project).padding(.horizontal, 12).padding(.top, 8)
                    BoardView(project: project, view: view, tasks: shown, hidden: open.count - shown.count, addSection: { startNaming(nil) }, sectionMenu: { AnyView(menu($0)) })
                    archivedLink.padding(.horizontal, 20).padding(.vertical, 8)
                }
                .surface(tones)
            } else if view.completed, view.group == .section, state.settings.completedIn == "section" { CompletedTasks(projectId: project.id) { done, _, _ in list(state, view, open, shown, sections, done ?? []) } }
            else { list(state, view, open, shown, sections) }
        }
    }

    /** What is used most comes first, and what can't be taken back comes last. */
    @ViewBuilder private var actions: some View {
        let state = space.state, isOwner = project.ownerId == state.me
        Section {
            ViewMenu(page: .project, project: project)
            Button("Add section", systemImage: "rectangle.split.1x2") { startNaming(nil) }
        }
        Section {
            if !project.isInbox { Button("Edit project", systemImage: "pencil") { editing = true } }
            if state.settings.looks { Button("Look", systemImage: "paintpalette") { styling = true } }
            if project.isInbox { StartPageButton(page: "inbox") } else {
                Button(state.isShared(project.id) ? "People" : "Share", systemImage: "person.badge.plus") { sharing = true }
                Button(project.favorite ? "Remove from favorites" : "Add to favorites", systemImage: project.favorite ? "star.slash" : "star") { space.update(project, ["favorite": .bool(!project.favorite)]) }
            }
        }
        Section {
            if state.settings.uses(.templates) {
                Button("Add from a template", systemImage: "doc.on.doc") { using = TemplateUse(into: project.id) }
                Button("Save as template", systemImage: "square.and.arrow.down") { saving = true }
            }
            Button("Activity", systemImage: "clock") { open(.activity(project.id)) }
        }
        if !project.isInbox {
            Section {
                if isOwner {
                    Button(project.archived ? "Take out of the archive" : "Archive", systemImage: "archivebox") { withAnimation { space.archive(project, !project.archived) } }
                    Button("Delete project", systemImage: "trash", role: .destructive) { deleting = true }
                } else { Button("Leave project", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) { leaving = true } }
            }
        }
    }

    private func list(_ state: Overview, _ view: ViewOptions, _ open: [Task], _ shown: [Task], _ sections: [ProjectSection], _ done: [Task]? = nil) -> some View {
        PageList {
            if let look = state.look(of: project.id), look.hasHeader { LookHeader(look: look, project: project).frame(height: 118).listRowInsets(EdgeInsets()).listRowSeparator(.hidden) }
            PeopleRow(project: project) { sharing = true }.listRowSeparator(.hidden)
            if project.archived { ArchivedNote(project: project) }
            TemplateBanner(project: project)
            DoubleBanner(project: project)
            if view.group == .section {
                let isSorted = view.sort == .manual, ids = Set(sections.map(\.id)), completed = done ?? []
                let bySection = Dictionary(grouping: shown) { $0.sectionId.flatMap { ids.contains($0) ? $0 : nil } ?? "" }, doneBySection = Dictionary(grouping: completed) { $0.sectionId.flatMap { ids.contains($0) ? $0 : nil } ?? "" }
                TaskGroups(groups: [TaskGroup(id: "", tasks: state.sorted(bySection[""] ?? [], view), done: doneBySection[""] ?? [], sorted: isSorted, input: ["section_id": nil])] + sections.map { section in
                    let inside = bySection[section.id] ?? [], isShown = folding.shows(section, state.settings)
                    return TaskGroup(
                        id: section.id, header: AnyView(header(section, count: inside.count, isShown: isShown)), tasks: state.sorted(inside, view), isShown: isShown, done: doneBySection[section.id] ?? [], sorted: isSorted,
                        input: ["section_id": .string(section.id)]
                    )
                }, showProject: false)
            } else {
                TaskGroups(groups: state.groups(shown, view, project).map { group in
                    TaskGroup(id: group.id, header: group.title.isEmpty ? nil : AnyView(Heading(group.title)), tasks: group.tasks, sorted: view.group == .none && view.sort == .manual, input: view.group == .none ? [:] : group.input)
                }, showProject: false)
            }
            WaitingHint(count: open.count - shown.count, page: .project, project: project)
            archivedLink.listRowSeparator(.hidden)
            if view.completed, done == nil { CompletedSection(projectId: project.id) }
        }
        
        .overlay { if open.isEmpty, sections.isEmpty, state.archivedSections(of: project.id).isEmpty, !view.completed { Nothing(title: "Nothing here", mood: .calm, text: "Add a task to start with.") } }
    }

    /** Goes back first, or this page says that the project isn't here on its way out. */
    private func leave(_ then: @escaping () -> Void) {
        dismiss()
        Job {
            try? await Job.sleep(for: .milliseconds(450))
            withAnimation { then() }
        }
    }

    private var title: String { [space.state.look(of: project.id)?.emoji, project.name].compactMap { $0 }.joined(separator: " ") }

    @ViewBuilder private var archivedLink: some View {
        let count = space.state.archivedSections(of: project.id).count
        if count > 0 { Button("Archived sections (\(count))") { showsArchived = true }.type(.footnote).foregroundStyle(tones.muted).buttonStyle(.borderless) }
    }

    private func startNaming(_ section: ProjectSection?, before other: ProjectSection? = nil) {
        self.section = section
        above = other
        name = section?.name ?? ""
        naming = true
    }

    private func menu(_ section: ProjectSection) -> some View {
        Menu {
            let all = space.state.sections(of: project.id).map(\.id), index = all.firstIndex(of: section.id) ?? 0, isBoard = project.isBoard
            Button("Rename", systemImage: "pencil") { startNaming(section) }
            Button("Add section \(isBoard ? "to the left" : "above")", systemImage: "plus") { startNaming(nil, before: section) }
            if index > 0 { Button(isBoard ? "Move left" : "Move up", systemImage: isBoard ? "arrow.left" : "arrow.up") { withAnimation { space.moveSection(section.id, before: all[index - 1], in: project.id) } } }
            if index < all.count - 1 { Button(isBoard ? "Move right" : "Move down", systemImage: isBoard ? "arrow.right" : "arrow.down") { withAnimation { space.moveSection(section.id, before: index + 2 < all.count ? all[index + 2] : nil, in: project.id) } } }
            if space.origin(of: project.id)?.editing != true {
                Button("Archive", systemImage: "archivebox") {
                    withAnimation { space.archive(section) }
                    space.tell("“\(section.name)” archived") { space.archive(section, false) }
                }
            }
            Button("Delete", systemImage: "trash", role: .destructive) { removing = section }
        } label: { Label("Section actions", systemImage: "ellipsis").easyToTap() }
        .labelStyle(.iconOnly)
    }

    private func header(_ section: ProjectSection, count: Int, isShown: Bool) -> some View {
        HStack(spacing: 18) {
            Button { withAnimation(.snappy) { folding.set(section, !isShown) } } label: {
                HStack(spacing: 8) {
                    Text(section.name).type(.headline).foregroundStyle(tones.text)
                    if !isShown, count > 0 { Text("\(count)").type(.subheadline).foregroundStyle(tones.muted) }
                    Image(systemName: "chevron.right").imageScale(.small).foregroundStyle(tones.muted).rotationEffect(.degrees(isShown ? 90 : 0))
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityLabel(section.name).accessibilityValue(isShown ? "Shown" : "Folded, \(count) \(count == 1 ? "task" : "tasks")")
            menu(section)
            Button { add(NewTask(projectId: project.id, sectionId: section.id)) } label: { Label("Add task to \(section.name)", systemImage: "plus").easyToTap() }.labelStyle(.iconOnly)
        }
        .textCase(nil)
    }
}

@MainActor private func aboutDeleting(_ section: ProjectSection, _ state: Overview) -> String {
    let count = state.data.tasks.count { $0.sectionId == section.id && $0.parentId == nil && !$0.isDone }
    return count == 0 ? "Completed tasks in it go to the trash." : count == 1 ? "The open task in it goes to the trash, and so do completed ones." : "The \(count) open tasks in it go to the trash, and so do completed ones."
}

/** What is in them, and ways to get them back. */
private struct ArchivedSections: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.dismiss) private var dismiss
    let project: Project
    let show: (String) -> Void
    @State private var removing: ProjectSection?

    var body: some View {
        let state = space.state, archived = state.archivedSections(of: project.id)
        NavigationStack {
            PageForm {
                ForEach(archived) { section in
                    let tasks = state.data.tasks.filter { $0.sectionId == section.id && $0.parentId == nil && !$0.isDone }.sorted { $0.position < $1.position }
                    Section {
                        ForEach(tasks.prefix(20)) { task in
                            Button {
                                dismiss()
                                show(task.id)
                            } label: { Text(task.name).lineLimit(1).foregroundStyle(tones.muted) }
                        }
                        if tasks.count > 20 { Footnote("And \(tasks.count - 20) more") }
                        HStack {
                            Button("Unarchive") { withAnimation { space.archive(section, false) } }.foregroundStyle(tones.accent)
                            Spacer()
                            Button("Delete", role: .destructive) { removing = section }.foregroundStyle(tones.danger)
                        }
                        .buttonStyle(.borderless)
                    } header: { Heading(tasks.isEmpty ? section.name : "\(section.name)  \(tasks.count)") }
                }
            }
            .navigationTitle("Archived sections").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
        .onChange(of: archived.isEmpty) { if archived.isEmpty { dismiss() } }
        .alert("Delete “\(removing?.name ?? "")”?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { section in
            Button("Delete section", role: .destructive) { space.delete(section) }
            Button("Cancel", role: .cancel) {}
        } message: { Text(aboutDeleting($0, state)) }
    }
}

/** A new project, or changing one. */
struct ProjectSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let project: Project?
    let created: (String) -> Void
    @State private var name: String
    @State private var color: String
    @State private var layout: String
    /** As it was when this opened. Only what someone changes is sent, as others can change the rest meanwhile. */
    @State private var opened: Project?
    /** Whether the name and color are only for this person. */
    @State private var onlyMe = false
    @State private var others = false
    @FocusState private var isNaming: Bool

    init(project: Project? = nil, created: @escaping (String) -> Void = { _ in }) {
        self.project = project
        self.created = created
        _name = State(initialValue: project?.name ?? "")
        // Another one each time, to tell them apart.
        _color = State(initialValue: project?.color ?? projectColors.filter { $0.name != "gray" }.randomElement()!.name)
        _layout = State(initialValue: project?.layout ?? "list")
        _opened = State(initialValue: project)
    }

    var body: some View {
        NavigationStack {
            PageForm {
                TextField("Name", text: $name).focused($isNaming).submitLabel(.done).onSubmit { if !name.trimmed.isEmpty { save() } }.accessibilityIdentifier("project-name")
                LayoutPicker(layout: $layout)
                ColorGrid(color: color) { color = $0 ?? color }
                if let project, isTogether {
                    Section {
                        if isAllowed {
                            Picker("Name and color", selection: Binding(get: { onlyMe }, set: { value in
                                onlyMe = value
                                (name, color) = value ? (project.name, project.color) : (project.nameForAll, project.colorForAll)
                            })) {
                                Text("For everyone").tag(false)
                                Text("Only for me").tag(true)
                            }
                        }
                        if isDifferent { Button("Use the same as others") { (name, color) = (project.nameForAll, project.colorForAll) } }
                        if isOwner { Toggle("Others can change the name, color and look", isOn: $others) }
                    } footer: { if onlyMe { Footnote("Only you see this name and color.\(isDifferent ? " Others see “\(project.nameForAll)”." : "")") } }
                }
            }
            .onAppear {
                guard let project else { return isNaming = true }
                onlyMe = isTogether && (!isAllowed || project.ownName != nil || project.ownColor != nil)
                others = project.membersEdit
            }
            .navigationTitle(project == nil ? "New project" : "Edit project").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Save", action: save).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty) }
            }
        }
        .presentationDetents(isTogether ? [.large] : [.medium])
    }

    private var isOwner: Bool { project == nil || project?.ownerId == space.state.me }
    private var isTogether: Bool { project.map { !$0.isInbox && space.state.isShared($0.id) } ?? false }
    /** Whether they can change it for everyone. */
    private var isAllowed: Bool { isOwner || project?.membersEdit == true }
    private var isDifferent: Bool { onlyMe && project.map { name.trimmed != $0.nameForAll || color != $0.colorForAll } == true }

    private func save() {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if let project, let opened {
            var input: Fields = [:]
            if layout != opened.layout { input["layout"] = .string(layout) }
            if name != (onlyMe ? opened.name : opened.nameForAll) { input[onlyMe ? "own_name" : "name"] = onlyMe && name == project.nameForAll ? .null : .string(name) }
            if color != (onlyMe ? opened.color : opened.colorForAll) { input[onlyMe ? "own_color" : "color"] = onlyMe && color == project.colorForAll ? .null : .string(color) }
            if !onlyMe {
                // Or they wouldn't see what they just changed.
                if project.ownName != nil || project.ownColor != nil { (input["own_name"], input["own_color"]) = (.null, .null) }
            }
            if isOwner, isTogether, others != opened.membersEdit { input["members_edit"] = .bool(others) }
            if !input.isEmpty { space.update(project, input) }
        } else { created(space.addProject(name: name, color: color, layout: layout)) }
        dismiss()
    }
}

/** Like on the website. The one of the system moves while the panel comes up. */
private struct LayoutPicker: View {
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones
    @Binding var layout: String

    var body: some View {
        HStack(spacing: 10) {
            option("list", "List", "list.bullet")
            option("board", "Board", "rectangle.split.3x1")
        }
        .padding(.vertical, 4).accessibilityElement(children: .contain).accessibilityLabel("Layout")
    }

    private func option(_ value: String, _ name: String, _ icon: String) -> some View {
        let isChosen = layout == value, shape = RoundedRectangle(cornerRadius: 10 * theme.round)
        return Button { layout = value } label: {
            VStack(spacing: 4) {
                Image(systemName: icon).frame(height: 20)
                Text(name).type(.footnote, .semibold)
            }
            .frame(maxWidth: .infinity).padding(.vertical, 9)
            .foregroundStyle(isChosen ? tones.accent : tones.text).background(isChosen ? tones.accentSoft : .clear, in: shape)
            .overlay { shape.strokeBorder(isChosen ? tones.accent : tones.line, lineWidth: isChosen ? 2 : 1) }
            .contentShape(shape)
        }
        .buttonStyle(.plain).accessibilityIdentifier("layout-\(value)").accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}

/** Tasks across projects, for labels and such. */
struct QueryView: View {
    @Environment(Space.self) private var space
    let page: Page
    let title: String
    let tasks: @MainActor (Overview) -> [Task]

    var body: some View {
        let state = space.state, view = state.options(page), all = tasks(state)
        let shown = view.waiting ? all : all.filter { !state.isWaiting($0) }
        PageList {
            Section {
                TaskGroups(groups: state.groups(shown, view).map { TaskGroup(id: $0.id, header: $0.title.isEmpty ? nil : AnyView(Heading($0.title)), tasks: $0.tasks) }, showProject: view.group != .project)
                WaitingHint(count: all.count - shown.count, page: page)
            }.listSectionSeparator(.hidden, edges: .top)
        }
        
        .overlay { if all.isEmpty { Nothing(title: "Nothing here", mood: .calm, text: "No tasks fit here right now.") } }
        .refreshable { await space.synchronize() }
        .navigationTitle(title)
        .toolbar { ToolbarItem(placement: .secondaryAction) { ViewMenu(page: page) } }
        .adds(NewTask(label: page == .label ? String(title.dropFirst()) : nil, assigneeId: page == .assigned ? state.me : nil))
    }
}

/** Those are not part of the state, so they are loaded when shown. */
struct CompletedTasks<Content: View>: View {
    @Environment(Space.self) private var space
    var projectId: String?
    var search = ""
    /** Whether to load them, for where the rest stays the same. */
    var isNeeded = true
    /** Also gets whether they can't be loaded, and a way to get more. */
    @ViewBuilder let content: ([Task]?, Bool, (() -> Void)?) -> Content
    @State private var limit = 200
    @State private var loaded: [Task]?
    @State private var failed = false

    var body: some View {
        let path = "/tasks/completed?limit=\(limit)\(projectId.map { "&project_id=\($0)" } ?? "")\(search.isEmpty ? "" : "&search=\(search.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")")"
        content(loaded.map(merged), failed, (loaded?.count ?? 0) >= limit ? { limit += 200 } : nil)
            .task(id: "\(isNeeded) \(path) \(space.connection.loads)") {
                if !isNeeded { return }
                // Not for every letter.
                if !search.isEmpty { try? await Job.sleep(for: .milliseconds(250)) }
                if Job.isCancelled { return }
                if loaded == nil { loaded = space.remembered(path) }
                let fresh: [Task]? = await space.load(path)
                if Job.isCancelled { return }
                if let fresh { loaded = fresh }
                failed = loaded == nil
            }
    }

    /** What was completed on this device may not have reached the server yet. */
    private func merged(_ loaded: [Task]) -> [Task] {
        // What is loaded can be of the previous search, so this looks like the server does.
        let state = space.state, words = wordsOf(search)
        return (state.data.tasks + loaded.filter { state.task($0.id) == nil })
            .filter { task in task.isDone && (words.isEmpty || matches(task, words)) && (projectId == nil || (task.projectId == projectId && !state.isPutAway(task))) && !space.gone.contains(task.id) }.sorted { $0.completedAt! > $1.completedAt! }
    }
}

private func matches(_ task: Task, _ words: [String]) -> Bool {
    let text = fold("\(task.content)\n\(task.description)")
    return words.allSatisfy { text.contains($0) }
}

private struct CompletedSection: View {
    let projectId: String

    var body: some View {
        CompletedTasks(projectId: projectId) { tasks, _, _ in
            if let tasks, !tasks.isEmpty { Section { DoneRows(tasks: tasks, most: 20) } header: { Heading("Completed") } }
        }
    }
}

/** Completed ones, of which the last few are usually enough. */
struct DoneRows: View {
    @Environment(\.tones) private var tones
    let tasks: [Task]
    var most = 5
    @State private var count = 0

    var body: some View {
        let shown = max(count, most)
        ForEach(tasks.prefix(shown)) { CompletedRow(task: $0, others: tasks, showProject: false) }
        if tasks.count > shown { Button("Show \(min(50, tasks.count - shown)) more completed") { withAnimation { count = shown + 50 } }.type(.footnote).foregroundStyle(tones.muted).buttonStyle(.borderless).listRowSeparator(.hidden) }
    }
}

struct CompletedRow: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    let task: Task
    /** Its parents can be among these. */
    let others: [Task]
    var showProject = true

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            CheckButton(task: task, done: true) { space.reopen(task, others: others) }
            VStack(alignment: .leading, spacing: 3) {
                TaskName(task.content).foregroundStyle(.secondary)
                if showProject, let project = space.state.project(task.projectId), !project.isInbox { Text(project.name).type(.caption).foregroundStyle(.tertiary) }
            }
            .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
            .onTapGesture { open(.task(task.id)) }.accessibilityAddTraits(.isButton)
        }
        .taskRow(isGrouped: false)
        .swipeActions { Button("Delete", systemImage: "trash", role: .destructive) { space.delete([task]) }.tint(.red) }
    }
}

struct CompletedView: View {
    @Environment(Space.self) private var space
    @State private var search: String
    @State private var deleting = false

    init(search: String = "") { _search = State(initialValue: search) }

    var body: some View {
        let words = search.trimmed
        CompletedTasks(search: words) { tasks, failed, more in
            let days = Dictionary(grouping: tasks ?? []) { localDate(ms: $0.completedAt!) }, count = tasks?.count ?? 0
            PageList {
                ForEach(days.keys.sorted(by: >), id: \.self) { date in
                    Section { ForEach(days[date]!) { CompletedRow(task: $0, others: tasks ?? []) } } header: { Heading(formatDate(date, today: space.state.today)) }
                }
                if let more { Button("Show more", action: more).foregroundStyle(.tint).listRowSeparator(.hidden) }
            }
            .overlay {
                if tasks?.isEmpty == true { Nothing(title: words.isEmpty ? "Nothing completed yet" : "Nothing found", mood: words.isEmpty ? .calm : .puzzled, text: words.isEmpty ? "What you complete shows up here." : "No completed task has “\(words)” in its name or description.") }
                else if tasks == nil, failed { ContentUnavailableView("Not available right now", systemImage: "wifi.slash", description: Text("Completed tasks can be seen offline once you have opened this page before.")) }
                else if tasks == nil { ProgressView() }
            }
            .toolbar {
                if count > 0 { ToolbarItem(placement: .secondaryAction) { Button(words.isEmpty && more == nil ? "Delete all" : "Delete these", systemImage: "trash", role: .destructive) { deleting = true } } }
            }
            .alert(count == 1 ? "Delete this completed task?" : "Delete \(count) completed tasks?", isPresented: $deleting) {
                Button("Delete", role: .destructive) { withAnimation { space.delete(tasks ?? []) } }
                Button("Cancel", role: .cancel) {}
            } message: { Text("You can restore \(count == 1 ? "it" : "them") from the trash for a while. Your statistics stay the same.") }
        }
        .searchable(text: $search, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find a completed task").autocorrectionDisabled()
        .navigationTitle("Completed")
    }
}
