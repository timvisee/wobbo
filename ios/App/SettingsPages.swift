// The smaller pages of the settings.

import SwiftUI
import UniformTypeIdentifiers
import WobboCore

struct GeneralSettings: View {
    @Environment(Space.self) private var space

    var body: some View {
        let settings = space.state.settings
        func text(_ name: String, _ value: String) -> Binding<String> { Binding(get: { value }, set: { space.updateSettings([name: .string($0)]) }) }
        func flag(_ name: String, _ value: Bool) -> Binding<Bool> { Binding(get: { value }, set: { space.updateSettings([name: .bool($0)]) }) }
        return PageForm {
            Section("Date and time") {
                Picker("Week starts on", selection: Binding(get: { settings.weekStart }, set: { space.updateSettings(["week_start": JSON($0)]) })) { ForEach(0..<7, id: \.self) { Text(dayNames[$0]) } }
                Picker("Time", selection: text("time_format", settings.timeFormat)) {
                    Text("Like this iPhone").tag("auto")
                    Text("13:00").tag("24")
                    Text("1:00 PM").tag("12")
                }
            }
            Section("Planning") {
                Picker("Start page", selection: text("home", settings.home)) {
                    Text("Today").tag("today")
                    Text("Upcoming").tag("upcoming")
                    Text("Inbox").tag("inbox")
                }
                if settings.uses(.statistics) {
                    Picker("Daily goal", selection: Binding(get: { settings.goal }, set: { space.updateSettings(["goal": JSON($0)]) })) {
                        ForEach(Set([0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 15, 20, 25, 30, settings.goal]).sorted(), id: \.self) { Text($0 == 0 ? "No goal" : "\($0) \($0 == 1 ? "task" : "tasks")") }
                    }
                }
                if settings.uses(.plan) { Toggle("Suggest to plan my day", isOn: flag("plan_hint", settings.planHint)) }
            }
            Section {
                Toggle("Show the looks of projects", isOn: flag("looks", settings.looks))
                Picker("Subtasks in lists", selection: Binding(get: { settings.subtasks }, set: { value in
                    Folding.shared.forgetSubtasks()
                    space.updateSettings(["subtasks": .string(value)])
                })) {
                    Text("Shown in projects").tag("projects")
                    Text("Always shown").tag("shown")
                    Text("Folded").tag("folded")
                }
                Picker("Sections in lists", selection: Binding(get: { settings.foldSections }, set: { value in
                    Folding.shared.forgetSections()
                    space.updateSettings(["fold_sections": .bool(value)])
                })) {
                    Text("Shown").tag(false)
                    Text("Folded").tag(true)
                }
                Picker("Completed tasks", selection: text("completed_in", settings.completedIn)) {
                    Text("In their section").tag("section")
                    Text("Below everything").tag("below")
                }
            } header: { Text("Projects") } footer: { Footnote("Subtasks and sections are like this until you fold or unfold them yourself, which this iPhone remembers. Completed tasks only show once turned on under View.") }
        }
        .navigationTitle("General").navigationBarTitleDisplayMode(.inline)
    }
}

/** An export, to save somewhere. */
private struct Export: FileDocument {
    static let readableContentTypes = [UTType.json]
    let data: Data
    init(data: Data) { self.data = data }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}

struct DataSettings: View {
    @Environment(\.openURL) private var openURL
    @Environment(Space.self) private var space
    @State private var export: Export?
    @State private var busy = false
    /** Only known right after creating it. */
    @State private var link: String?
    @State private var renewing = false
    @State private var removing = false

    var body: some View {
        let website = URL(string: "\(space.account.server)/settings/data")!, has = space.state.user?.hasCalendar == true
        PageForm {
            Section {
                Button("Import on the website", systemImage: "square.and.arrow.down") { openURL(website) }
            } header: { Text("Import") } footer: { Footnote("Bring your tasks along from another app, or from an export of Wobbo. You choose what to add on the website, and find it here right after.") }
            if space.state.data.server.accountSync {
                Section {
                    Button("Sync on the website", systemImage: "arrow.triangle.2.circlepath") { openURL(website) }
                } header: { Text("Keep in sync") } footer: { Footnote("Keep Wobbo and another account the same, both ways or only one. You set it up on the website, and what changes shows up here too.") }
            }
            Section {
                Button("Save export", systemImage: "square.and.arrow.up") {
                    busy = true
                    Job {
                        export = await space.export().map(Export.init)
                        busy = false
                    }
                }
                .disabled(busy)
            } header: { Text("Export") } footer: { Footnote("Save all projects, tasks and comments you have access to, including completed tasks, as a JSON file.") }
            Section {
                if let link {
                    LinkRow(link: link)
                    Footnote("Copy it now, it won’t be shown again.")
                }
                Button(has ? "Create a new link" : "Create link", systemImage: "calendar") { if has { renewing = true } else { create() } }.disabled(busy)
                if has { Button("Remove link", role: .destructive) { removing = true } }
            } header: { Text("Calendar") } footer: { Footnote("Show tasks with a date in your calendar app, by subscribing to a private link. Anyone who has the link can see these tasks.") }
        }
        .navigationTitle("Import, export and calendar").navigationBarTitleDisplayMode(.inline)
        .fileExporter(isPresented: Binding(get: { export != nil }, set: { if !$0 { export = nil } }), document: export, contentType: .json, defaultFilename: "wobbo-\(space.state.today)") { result in
            switch result {
            case .success: space.tell("Export saved")
            case .failure: space.tell("The file couldn’t be saved", error: true)
            }
        }
        .alert("Create a new calendar link?", isPresented: $renewing) {
            Button("Create new link", action: create)
            Button("Cancel", role: .cancel) {}
        } message: { Text("Calendars that use the current one stop updating.") }
        .alert("Remove the calendar link?", isPresented: $removing) {
            Button("Remove calendar link", role: .destructive) {
                Job {
                    guard await space.request("DELETE", "/me/calendar") != nil else { return }
                    link = nil
                    space.tell("Calendar link removed")
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Calendars that use it stop updating.") }
    }

    private func create() {
        busy = true
        Job {
            if let path = await space.request("POST", "/me/calendar")?["path"]?.text { link = space.account.server + path }
            busy = false
        }
    }
}

struct TipsView: View {
    @Environment(Space.self) private var space

    var body: some View {
        let settings = space.state.settings
        PageForm {
            Section("With your fingers") {
                tip("Tap the circle", "Complete a task")
                tip("Tap its name", "See and change everything about it")
                tip("Swipe to the right", "Complete it")
                tip("Swipe to the left", "Pick a date, or delete it")
                tip("Hold it", "See what you can do with it, or select several")
                tip("Hold and drag", "Move it to another place. On a board, that works for sections too.")
                tip("Pull down", "Check for changes")
            }
            Section("Without opening the app") {
                tip("Hold the icon of Wobbo", "Add a task, search or go to today")
                tip("Widgets", "See your lists on the home screen and check things off. Hold an empty spot there to add them.")
                tip("Share something to Wobbo", "Add it as a task, such as a page or a message")
            }
            Section {
                tip("tomorrow 17:00, next friday, 5 jan, in 2 weeks", "Date and time")
                tip("every day, every 2 weeks on mon, every last day", "Repeat")
                tip("every! 3 days", "Repeat, counting from when you complete it")
                if settings.uses(.chores) { tip("every ~2 weeks, about every month", "Repeat roughly, never overdue") }
                if settings.uses(.waiting) { tip("wait until monday, wait until &task", "Hide it until then") }
                tip("&task", "Mention another task")
                tip("#project /section", "Where it goes")
                tip("@label", "Label")
                tip("+name", "Assign")
                tip("p1, p2, p3", "Priority")
            } header: { Text("Type these when adding a task") } footer: { Footnote("What is recognized shows up below the name. Tap it there to keep it as plain text. Paste a list to add every line as a task.") }
            Section("In descriptions and comments") {
                tip("**bold**, *italic*, ~~gone~~", "Bold, italic and crossed out")
                tip("- item, 1. item", "A list")
                tip("- [ ] item", "A box to check off")
                tip("# title, > quote, `code`", "Titles, quotes and code")
                tip("[name](https://…)", "A link with a name")
                tip("&task", "A link to another task")
            }
        }
        .navigationTitle("Tips").navigationBarTitleDisplayMode(.inline)
    }

    private func tip(_ what: String, _ meaning: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            // As it is, without making it bold and such.
            Text(verbatim: what).type(.subheadline, .semibold)
            Footnote(meaning)
        }
    }
}

struct AboutView: View {
    @Environment(Space.self) private var space
    private let source = "https://github.com/timvisee/wobbo"

    var body: some View {
        let server = space.state.data.server
        PageForm {
            Section {
                HStack(spacing: 16) {
                    Mascot(mood: .hello, size: 104)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Wobbo").type(.title, .bold)
                        Footnote("App \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "")")
                        if let version = server.version { Footnote("Server \(version)") }
                    }
                }
                Text("A calm todo app for yourself, your household or your team, that runs on a server of your own.\(server.name == "Wobbo" ? "" : " This one is called \(server.name).")")
            }
            Section {
                page("", "Wobbo on GitHub", "The source code")
                page("/releases", "What’s new", "What changed in each version")
                page("/blob/master/docs/features.md", "Everything it can do", "With tips, and what you can type")
                page("/tree/master/docs", "Documentation", "About running a server, backups and the API")
                page("/issues", "Report a problem", "Or suggest something")
            }
            Section {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 96))], spacing: 12) {
                    ForEach(Mood.allCases, id: \.self) { mood in
                        VStack(spacing: 2) {
                            Mascot(mood: mood, size: 88)
                            Footnote(mood.title)
                        }
                    }
                }
                .padding(.vertical, 6)
            } header: { Text("Meet Wobbo") } footer: { Footnote("The face of the app. Sometimes tips over, and always comes back up. You’ll run into each other here and there.") }
        }
        .navigationTitle("About").navigationBarTitleDisplayMode(.inline)
    }

    private func page(_ path: String, _ title: String, _ about: String) -> some View {
        Link(destination: URL(string: source + path)!) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(.tint)
                Footnote(about)
            }
        }
    }
}

/** Ways for the server to tell something itself, besides the reminders on this device. */
struct ServerNotifications: View {
    @Environment(Space.self) private var space
    struct Status: Decodable {
        struct Email: Decodable {
            let address: String
            let on: Bool
            let problem: String?
        }
        struct Ntfy: Decodable {
            let url: String
            let has_token: Bool
            let problem: String?
        }
        let allowed: Bool
        let local: Bool
        let email: Email?
        let ntfy: Ntfy?
    }
    @Binding var status: Status?
    @State private var emailOn: Bool?
    @State private var settingUp = false
    @State private var testing = false

    var body: some View {
        Group {
            if let status, status.allowed || status.email != nil {
                Section("In other ways") {
                    if let email = status.email {
                        Toggle(isOn: Binding(get: { emailOn ?? email.on }, set: { value in
                            emailOn = value
                            Job {
                                _ = await space.request(value ? "PUT" : "DELETE", "/me/notifications/email")
                                await reload()
                                emailOn = nil
                            }
                        })) {
                            Text("By email")
                            Footnote("To \(email.address)")
                        }
                        ErrorText(email.problem.map { "The last one didn’t arrive. \($0)." })
                    }
                    if status.allowed, space.state.user?.demoUntil == nil {
                        SettingRow(title: "With an ntfy topic", about: status.ntfy?.url ?? "For other devices, such as a computer") {
                            Button(status.ntfy == nil ? "Set up" : "Change") { settingUp = true }.sheet(isPresented: $settingUp) { NtfySheet(current: status.ntfy, isLocal: status.local) { Job { await reload() } } }
                        }
                        if let ntfy = status.ntfy {
                            ErrorText(ntfy.problem.map { "The last one didn’t arrive. \($0)." })
                            Button(testing ? "Sending…" : "Send a test", action: test).disabled(testing)
                            Button("Stop using ntfy", role: .destructive) {
                                Job {
                                    _ = await space.request("DELETE", "/me/notifications/ntfy")
                                    await reload()
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    private func reload() async { if let fresh: Status = await space.load("/me/notifications") { status = fresh } }

    private func test() {
        testing = true
        Job {
            if let result = await space.request("POST", "/me/notifications/ntfy/test") {
                if let problem = result["error"]?.text { space.tell("That didn’t work. \(problem)", error: true) } else { space.tell("Sent, it should arrive any moment") }
            }
            await reload()
            testing = false
        }
    }
}

private struct NtfySheet: View {
    let current: ServerNotifications.Status.Ntfy?
    let isLocal: Bool
    let done: () -> Void
    @State private var url = ""
    @State private var token = ""

    var body: some View {
        AskSheet(
            title: "Notifications with ntfy", button: "Save", isReady: !url.trimmed.isEmpty,
            ask: ("PUT", "/me/notifications/ntfy", token.trimmed.isEmpty ? ["url": .string(url.trimmed)] : ["url": .string(url.trimmed), "token": .string(token.trimmed)]), done: { _ in done() }
        ) {
            Section {
                TextField("https://ntfy.sh/a-name-that-nobody-guesses", text: $url).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled().accessibilityLabel("Topic address")
                SecureField(current?.has_token == true ? "Access token, unchanged" : "Access token, optional", text: $token)
            } footer: { Footnote("Subscribe to the same topic in the ntfy app. Without a token, anyone who knows its name can read along.\(isLocal ? "" : " The address has to be public.")") }
        }
        .onAppear { url = current?.url ?? "" }
    }
}
