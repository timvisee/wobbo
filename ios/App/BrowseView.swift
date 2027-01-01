import SwiftUI
import WobboCore

struct BrowseView: View {
    @Environment(\.theme) private var theme
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @State private var adding = false
    @State private var using: TemplateUse?
    @Environment(AppModel.self) private var model

    var body: some View {
        let state = space.state, projects = state.activeProjects.filter { !$0.isInbox }, favorites = projects.filter(\.favorite)
        let archived = state.data.projects.filter(\.archived)
        PageForm {
            Section {
                if let inbox = state.activeProjects.first(where: \.isInbox) { item("Inbox", "tray", .project(inbox.id), state.count(of: inbox.id)) }
                if projects.contains(where: { state.isShared($0.id) }) { item("Assigned to me", "person", .assigned, state.open.count { $0.assigneeId == state.me }) }
                item("Waiting", "hourglass", .waiting, state.waitingTasks.count)
                item("Completed", "checkmark.circle", .completed)
                if state.settings.uses(.statistics) { item("Statistics", "chart.bar", .statistics) }
                item("Activity", "clock", .activity(nil))
                item("Trash", "trash", .trash)
            }
            if !favorites.isEmpty { Section("Favorites") { ForEach(favorites) { row($0) } } }
            Section {
                ForEach(projects.filter { !$0.favorite }) { row($0) }
                Button("Add project", systemImage: "plus") { adding = true }.foregroundStyle(.tint)
                if state.settings.uses(.templates) { Button("Use a template", systemImage: "doc.on.doc") { using = TemplateUse() }.foregroundStyle(.tint) }
            } header: { Text("Projects") }
            if !state.labels.isEmpty { Section("Labels") { ForEach(state.labels.sorted { (state.label($0)?.favorite ?? false) && !(state.label($1)?.favorite ?? false) }, id: \.self) { name in NavigationLink(value: Route.label(name)) { Label { Text("@\(name)") } icon: { LabelMark(name: name) } } } } }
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
    }

    private func row(_ project: Project) -> some View {
        NavigationLink(value: Route.project(project.id)) {
            HStack(spacing: 14) {
                ProjectMark(project: project).frame(width: 22)
                Text(project.name)
                if space.state.isShared(project.id) { Image(systemName: "person.2").type(.caption).foregroundStyle(.secondary) }
            }
            .badge(space.state.count(of: project.id))
        }
    }

    private func item(_ title: String, _ icon: String, _ route: Route, _ count: Int = 0) -> some View {
        NavigationLink(value: route) { Label(title, systemImage: icon).badge(count) }
    }
}

/** Short, to tell accounts apart. */
func host(_ account: Account) -> String { account.server.components(separatedBy: "://").last ?? account.server }

struct SearchView: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @State private var text = ""

    var body: some View {
        let state = space.state, query = text.trimmingCharacters(in: .whitespaces)
        let tasks = state.search(query), projects = query.isEmpty ? [] : state.activeProjects.filter { $0.name.localizedStandardContains(query) }
        PageList {
            if !projects.isEmpty { Section("Projects") { ForEach(projects) { project in NavigationLink(value: Route.project(project.id)) { HStack { ProjectMark(project: project); Text(project.name) } } } } }
            if !tasks.isEmpty { Section("Tasks") { TaskRows(tasks: Array(tasks.prefix(100))) } }
        }
        .overlay {
            if query.isEmpty { ContentUnavailableView("Search your tasks", systemImage: "magnifyingglass", description: Text("By name, description or label.")) }
            else if tasks.isEmpty, projects.isEmpty { ContentUnavailableView.search(text: query) }
        }
        .navigationTitle("Search")
        .searchable(text: $text, prompt: "Tasks and projects")
    }
}

struct SettingsView: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @State private var leaving = false

    var body: some View {
        let state = space.state
        func setting(_ name: String, _ value: String) -> Binding<String> { Binding(get: { value }, set: { space.updateSettings([name: .string($0)]) }) }
        return PageForm {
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
                NavigationLink("Appearance", value: Route.appearance)
                NavigationLink("Reminders", value: Route.reminders)
                NavigationLink("Features", value: Route.features)
                NavigationLink("Labels", value: Route.labels)
                if state.settings.uses(.templates) { NavigationLink("Templates", value: Route.templates) }
            }
            Section("Dates") {
                Picker("Time", selection: setting("time_format", state.settings.timeFormat)) {
                    Text("Like this device").tag("auto")
                    Text("13:00").tag("24")
                    Text("1:00 PM").tag("12")
                }
                Picker("Week starts on", selection: Binding(get: { state.settings.weekStart }, set: { space.updateSettings(["week_start": JSON($0)]) })) { ForEach(0..<7, id: \.self) { Text(dayNames[$0]) } }
            }
            Section {
                Link("Open the website", destination: URL(string: space.account.server)!).foregroundStyle(.tint)
                Button("Sign out", role: .destructive) { leaving = true }.foregroundStyle(tones.danger)
            } footer: { Footnote("Other settings are on the website. Signing out removes everything of this account from this iPhone.") }
        }
        .navigationTitle("Settings").navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Sign out?", isPresented: $leaving, titleVisibility: .visible) {
            Button("Sign out", role: .destructive) { Job { await model.remove(space.account.key) } }
        } message: {
            if space.hasChanges { Text(space.connection.waiting == 1 ? "1 change wasn’t sent yet, and will be lost." : "\(space.connection.waiting) changes weren’t sent yet, and will be lost.") }
        }
    }
}
