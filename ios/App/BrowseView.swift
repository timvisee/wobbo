import SwiftUI
import WobboCore

struct BrowseView: View {
    @Environment(\.theme) private var theme
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @State private var adding = false
    @State private var using: TemplateUse?
    @State private var opened: Opened?
    @State private var emptying = false
    /** The label to delete. */
    @State private var deleting: String?
    /** The project to delete or leave. */
    @State private var removing: Project?
    @State private var labeling = false
    @Environment(\.add) private var add
    @Environment(AppModel.self) private var model

    /** What a menu opened. */
    private enum Opened: Identifiable {
        case edit(Project), look(Project), people(Project), label(String)
        var id: String {
            switch self {
            case .edit(let project): "edit \(project.id)"
            case .look(let project): "look \(project.id)"
            case .people(let project): "people \(project.id)"
            case .label(let name): "label \(name)"
            }
        }
    }

    var body: some View {
        let state = space.state, projects = state.activeProjects.filter { !$0.isInbox }, favorites = projects.filter(\.favorite)
        let archived = state.data.projects.filter(\.archived), others = projects.filter { !$0.favorite }, starred = state.labels.filter { state.label($0)?.favorite == true }
        PageForm {
            if let until = state.user?.demoUntil { DemoPill(until: until) }
            Section {
                if let inbox = state.activeProjects.first(where: \.isInbox) { item("Inbox", "tray", .project(inbox.id), state.count(of: inbox.id)).contextMenu {
                    Button("Add task", systemImage: "plus") { add(NewTask(projectId: inbox.id)) }
                    StartPageButton(page: "inbox")
                } }
                if projects.contains(where: { state.isShared($0.id) }) { item("Assigned to me", "person", .assigned, state.open.count { $0.assigneeId == state.me }) }
                if state.settings.uses(.waiting) || !state.waitingTasks.isEmpty { item("Waiting", waitIcon, .waiting, state.waitingTasks.count) }
                item("Completed", "checkmark.circle", .completed)
                if state.settings.uses(.statistics) { item("Statistics", "chart.bar", .statistics) }
                item("Activity", "clock", .activity(nil))
                item("Trash", "trash", .trash).contextMenu { Button("Empty trash", systemImage: "trash", role: .destructive) { emptying = true } }
            }
            if !favorites.isEmpty || !starred.isEmpty {
                Section("Favorites") {
                    ForEach(favorites) { row($0) }.onMove { reorder(favorites, $0, $1) }
                    ForEach(starred, id: \.self) { row($0) }
                }
            }
            Section {
                ForEach(others) { row($0) }.onMove { reorder(others, $0, $1) }
                Button("Add project", systemImage: "plus") { adding = true }.foregroundStyle(.tint)
                if state.settings.uses(.templates) { Button("Use a template", systemImage: "doc.on.doc") { using = TemplateUse() }.foregroundStyle(.tint) }
            } header: { Text("Projects") }
            Section("Labels") {
                ForEach(state.labels.filter { !starred.contains($0) }, id: \.self) { row($0) }
                Button("New label", systemImage: "plus") { labeling = true }.foregroundStyle(.tint)
            }
            if !archived.isEmpty { Section { DisclosureGroup("Archived") { ForEach(archived) { row($0) } } } }
        }
        .environment(\.tones, theme.side)
        .refreshable { await space.synchronize() }
        .navigationTitle("Browse")
        .toolbar {
            ToolbarItem(placement: .topBarLeading) { Button("Settings", systemImage: "gearshape") { open(.settings) } }
            if model.accounts.count > 1 {
                ToolbarItem(placement: .topBarLeading) {
                    Menu("Accounts", systemImage: "person.crop.circle") {
                        Picker("Account", selection: Binding(get: { space.account.key }, set: { model.show($0) })) { ForEach(model.accounts, id: \.key) { Text("\($0.name), \(host($0))").tag($0.key) } }
                    }
                }
            }
        }
        .adds(NewTask())
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                let unread = state.data.unread.count
                Button(unread == 0 ? "Notifications" : "Notifications, \(unread) unread", systemImage: unread == 0 ? "bell" : "bell.badge.fill") { open(.notices) }
            }
        }
        .sheet(isPresented: $adding) { ProjectSheet { open(.project($0)) } }
        .sheet(item: $using) { UseTemplateSheet(use: $0) }
        .sheet(isPresented: $labeling) { LabelEditor(previous: nil) }
        .alert(removing.map { "\($0.ownerId == state.me ? "Delete" : "Leave") “\($0.name)”?" } ?? "", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { project in
            if project.ownerId == state.me { Button("Delete project", role: .destructive) { withAnimation { space.delete(project) } } }
            else { Button("Leave project", role: .destructive) { withAnimation { space.removeMember(project, state.me) } } }
            Button("Cancel", role: .cancel) {}
        } message: { Text($0.ownerId == state.me ? "This deletes all of its tasks too\(state.isShared($0.id) ? ", for everyone in it" : "")." : "Someone has to add you again to get it back.") }
        .sheet(item: $opened) { opened in
            switch opened {
            case .edit(let project): ProjectSheet(project: project)
            case .look(let project): LookSheet(project: project)
            case .people(let project): ShareSheet(id: project.id)
            case .label(let name): LabelEditor(previous: name)
            }
        }
        .alert("Empty the trash?", isPresented: $emptying) {
            Button("Empty trash", role: .destructive) { Job { await space.request("DELETE", "/trash") } }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Everything in it is deleted for good, also what others deleted in projects you share. This can’t be undone.") }
        .alert("Delete @\(deleting ?? "")?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), presenting: deleting) { name in
            Button("Delete label", role: .destructive) { space.deleteLabel(name) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in Text("It’s taken off all tasks, also for others in projects you share. The tasks stay.") }
    }

    private func row(_ label: String) -> some View {
        NavigationLink(value: Route.label(label)) { Label { Text("@\(label)") } icon: { LabelMark(name: label) } }.contextMenu { labelMenu(label) }
    }

    @ViewBuilder private func labelMenu(_ name: String) -> some View {
        let saved = space.state.label(name), isFavorite = saved?.favorite == true
        Button("Add task", systemImage: "plus") { add(NewTask(label: name)) }
        Button(isFavorite ? "Remove from favorites" : "Add to favorites", systemImage: isFavorite ? "star.slash" : "star") { space.saveLabel(name, color: saved?.color ?? "gray", favorite: !isFavorite, previous: name) }
        Button("Edit label", systemImage: "pencil") { opened = .label(name) }
        Button("Delete label", systemImage: "trash", role: .destructive) { deleting = name }
    }

    @ViewBuilder private func projectMenu(_ project: Project) -> some View {
        let state = space.state, isOwner = project.ownerId == state.me
        if !project.archived { Button("Add task", systemImage: "plus") { add(NewTask(projectId: project.id)) } }
        Button("Edit project", systemImage: "pencil") { opened = .edit(project) }
        if state.settings.looks { Button("Look", systemImage: "paintpalette") { opened = .look(project) } }
        Button(state.isShared(project.id) ? "People" : "Share", systemImage: "person.badge.plus") { opened = .people(project) }
        Button(project.favorite ? "Remove from favorites" : "Add to favorites", systemImage: project.favorite ? "star.slash" : "star") { space.update(project, ["favorite": .bool(!project.favorite)]) }
        Button("Activity", systemImage: "clock") { open(.activity(project.id)) }
        Divider()
        if isOwner {
            Button(project.archived ? "Take out of the archive" : "Archive", systemImage: "archivebox") { withAnimation { space.archive(project, !project.archived) } }
            Button("Delete project", systemImage: "trash", role: .destructive) { removing = project }
        } else { Button("Leave project", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) { removing = project } }
    }

    private func reorder(_ shown: [Project], _ from: IndexSet, _ to: Int) {
        var ids = shown.map(\.id)
        ids.move(fromOffsets: from, toOffset: to)
        space.reorderProjects(ids)
    }

    private func row(_ project: Project) -> some View {
        NavigationLink(value: Route.project(project.id)) {
            HStack(spacing: 14) {
                ProjectMark(project: project).frame(width: 22).accessibilityHidden(true)
                let isShared = space.state.isShared(project.id)
                Text(project.name).accessibilityLabel(isShared ? "\(project.name), shared" : project.name)
                if isShared { Image(systemName: "person.2").type(.caption).foregroundStyle(.secondary).accessibilityHidden(true) }
            }
            .badge(space.state.count(of: project.id))
        }
        .contextMenu { projectMenu(project) }
    }

    private func item(_ title: String, _ icon: String, _ route: Route, _ count: Int = 0) -> some View {
        NavigationLink(value: route) { Label { Text(title) } icon: { Image(icon: icon) }.badge(count) }
    }
}

/** Short, to tell accounts apart. */
func host(_ account: Account) -> String { account.server.components(separatedBy: "://").last ?? account.server }

/** The page that `text` finds, or something else to do with it. */
private struct Place: Identifiable {
    let id: String
    let name: String
    let icon: String
    var hint = ""
    /** Other words to find it with. */
    var words = ""
    var project: Project?
    /** Of those to show before anything is typed. */
    var group = ""
    let run: @MainActor () -> Void
}

struct SearchView: View {
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @Environment(\.open) private var open
    @Environment(\.add) private var add
    @State private var text = ""
    @State private var using: TemplateUse?
    @State private var adding = false
    /** How many tasks to show. */
    @State private var most = 40

    var body: some View {
        let state = space.state, query = text.trimmed, words = wordsOf(query)
        let tasks = state.search(query), places = places(state)
        let near = words.isEmpty ? [] : Array(places.filter { startsWords($0.name, words) }.prefix(8)), ids = Set(near.map(\.id))
        let others = words.isEmpty ? [] : places.filter { !ids.contains($0.id) && startsWords("\($0.hint) \($0.name) \($0.words)", words) }.prefix(10)
        PageList {
            if query.isEmpty {
                ForEach(["Go to", "Projects", "Labels", "More"], id: \.self) { group in
                    let all = places.filter { $0.group == group }
                    if !all.isEmpty { Section { ForEach(all) { row($0) } } header: { Heading(group) } }
                }
            }
            ForEach(near) { row($0) }
            if !tasks.isEmpty { Section {
                TaskRows(tasks: Array(tasks.prefix(most)))
                if tasks.count > most { Button("\(tasks.count - most) more", systemImage: "chevron.down") { most += 200 }.foregroundStyle(.tint) }
            } header: { Heading("Tasks") } }
            if !others.isEmpty { Section { ForEach(others) { row($0) } } header: { Heading("Also") } }
            if !query.isEmpty {
                Section {
                    Button("Add task “\(query)”", systemImage: "plus") { add(NewTask(text: query)) }
                    Button("Find “\(query)” in completed tasks", systemImage: "magnifyingglass") { open(.found(query)) }
                }
                .foregroundStyle(.tint)
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .onChange(of: text) { most = 40 }
        .navigationTitle("Search")
        .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: "Tasks, projects, settings and more").autocorrectionDisabled()
        .sheet(item: $using) { UseTemplateSheet(use: $0) }
        .sheet(isPresented: $adding) { ProjectSheet { open(.project($0)) } }
    }

    private func row(_ place: Place) -> some View {
        Button(action: place.run) {
            HStack(spacing: 12) {
                Group { if let project = place.project { ProjectMark(project: project) } else { Image(icon: place.icon).foregroundStyle(.secondary) } }.frame(width: 26)
                Text(place.name)
                Spacer()
                Text(place.hint).type(.footnote).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func places(_ state: Overview) -> [Place] {
        func page(_ name: String, _ icon: String, _ route: Route, _ words: String = "", hint: String = "", group: String = "Go to") -> Place { Place(id: "page \(name)", name: name, icon: icon, hint: hint, words: words, group: group) { open(route) } }
        var all = [Place(id: "today", name: "Today", icon: "star", group: "Go to") { model.target = .today }, Place(id: "upcoming", name: "Upcoming", icon: "calendar", group: "Go to") { model.target = .upcoming }]
        if let inbox = state.data.inbox { all.append(page("Inbox", "tray", .project(inbox.id))) }
        if state.settings.uses(.plan) { all.append(page("Plan my day", "sun.max", .plan)) }
        all.append(page("Assigned to me", "person", .assigned))
        if state.settings.uses(.waiting) || !state.waitingTasks.isEmpty { all.append(page("Waiting", waitIcon, .waiting)) }
        all.append(page("Completed", "checkmark.circle", .completed))
        if state.settings.uses(.statistics) { all.append(page("Statistics", "chart.bar", .statistics)) }
        all += [page("Activity", "clock", .activity(nil)), page("Trash", "trash", .trash, "deleted"), page("Settings", "gearshape", .settings), page("Notifications", "bell", .notices, group: "More")]
        func project(_ project: Project, _ hint: String) -> Place { Place(id: project.id, name: project.name, icon: "list.bullet", hint: hint, project: project, group: hint.isEmpty ? "Projects" : "") { open(.project(project.id)) } }
        all += state.activeProjects.filter { !$0.isInbox }.map { project($0, "") }
        all += state.labels.map { label in Place(id: "@\(label)", name: "@\(label)", icon: "tag", words: label, group: "Labels") { open(.label(label)) } }
        all.append(Place(id: "new", name: "New project", icon: "plus", words: "create list add", group: "More") { adding = true })
        if state.settings.uses(.templates) {
            all += (state.data.templates + exampleTemplates).map { template in Place(id: "template \(template.id) \(template.name)", name: template.name, icon: "doc.on.doc", hint: template.id.isEmpty ? "Use example" : "Use template", words: "templates") { using = TemplateUse(template: template) } }
        }
        all += settingPages(state).map { page($0.title, $0.icon, $0.route, "\($0.about) \($0.words)", hint: "Settings", group: $0.route == .tips ? "More" : "") }
        return all + state.data.projects.filter(\.archived).map { project($0, "Archived") }
    }
}

@MainActor private func settingPages(_ state: Overview) -> [(title: String, about: String, icon: String, route: Route, words: String)] {
    [
        ("Appearance", "Theme, colors, font and spacing", "paintpalette", .appearance, "dark light mode night theme color text size wallpaper"),
        ("General", "Date and time, start page and planning", "gearshape", .general, "week clock 24 hours goal home"),
        ("Reminders", "What to be reminded of, and where", "bell", .reminders, "notifications push email ntfy"),
        ("Features", "Turn off what you don’t use", "switch.2", .features, "plan templates chores waiting statistics"),
        ("Labels", "Names, colors and favorites", "tag", .labels, "tags"),
    ] + (state.settings.uses(.templates) ? [("Templates", "Projects and tasks to use again", "doc.on.doc", .templates, "")] : []) + [
        ("Account", "Name, password and devices", "person.crop.circle", .account, "email sign out two-step sessions delete security sso"),
        ("Import, export and calendar", "Move your tasks in or out", "square.and.arrow.up", .data, "backup csv json ics subscribe sync account"),
        ("Tips", "Gestures, and what you can type", "questionmark.circle", .tips, "help how to gestures swipe"),
        ("About", "Version, source code and problems", "info.circle", .about, "github report"),
    ]
}

struct SettingsView: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @State private var leaving = false

    var body: some View {
        let state = space.state
        PageForm {
            Section(model.accounts.count > 1 ? "Accounts" : "Account") {
                ForEach(model.accounts, id: \.key) { account in
                    Button { model.show(account.key) } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(account.name)
                                Footnote("\(account.email) · \(host(account))")
                                if account.session == nil { Text("Signed out").type(.footnote).foregroundStyle(tones.danger) }
                            }
                            Spacer()
                            if model.accounts.count > 1, account.key == space.account.key { Image(systemName: "checkmark").foregroundStyle(tones.accent) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).allowsHitTesting(account.key != space.account.key).accessibilityAddTraits(account.key == space.account.key ? .isSelected : [])
                }
                Button("Add account", systemImage: "plus") { model.isAdding = true }.foregroundStyle(.tint)
            }
            Section {
                ForEach(settingPages(state), id: \.title) { page in
                    NavigationLink(value: page.route) {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(page.title)
                                Footnote(page.about)
                            }
                        } icon: { Image(systemName: page.icon) }
                    }
                }
            }
            Section("On the website") {
                website("API keys and webhooks", "key", "/settings/api")
                website("Wall displays", "display", "/settings/data")
                if state.user?.isAdmin == true { website("Administration", "shield", "/admin") }
            }
            Section { Button("Sign out", role: .destructive) { leaving = true }.foregroundStyle(tones.danger) }
        }
        .navigationTitle("Settings").navigationBarTitleDisplayMode(.inline)
        .signsOut($leaving)
    }

    private func website(_ title: String, _ icon: String, _ path: String) -> some View { Link(destination: URL(string: space.account.server + path)!) { Label(title, systemImage: icon) } }
}
