// Widgets for the home screen and lock screen.

import AppIntents
import SwiftUI
import WidgetKit
import WobboCore

@main
struct Widgets: WidgetBundle {
    var body: some Widget {
        TodayWidget()
        ListWidget()
        AddWidget()
    }
}

struct Shown: TimelineEntry {
    let date: Date
    var theme = Home.theme
    var account: Account?
    var page = "/today"
    var content: PageContent?
    var today = ""
    var hour12 = false
    var accent = "green"
    var look = Appearance()
    /** What to say when there is nothing to show. */
    var hint = "Open Wobbo to sign in"
    /** By task. */
    var due: [String: String] = [:]
    var projects: [String: String] = [:]

    func link(_ page: String) -> URL? { account.map { PageLink(server: $0.server, page: page, user: $0.userId).url } }
}

/** Until the day ends, as other tasks are due then. The app says when something changes before that. */
@MainActor private func entries(_ key: String?, _ page: String, patience: TimeInterval) async -> [Shown] {
    let accounts = Vault.load(), account = accounts.first { $0.key == key ?? Home.current } ?? (key == nil ? accounts.first { $0.session != nil } : nil)
    guard let account, let state = await lookIn(account, Home.storage(account.key), userAgent: Device.userAgent, patience: patience) else { return [Shown(date: .now)] }
    func shown(_ state: Overview, _ date: Date) -> Shown {
        let hour12 = state.hour12
        guard let content = contentOf(state, page: page) else { return Shown(date: date, hint: "This list isn’t there anymore") }
        var entry = Shown(date: date, account: account, page: page, content: content, today: state.today, hour12: hour12, accent: state.accent, look: state.settings.look)
        for task in content.groups.flatMap(\.tasks) {
            let time = task.isFlexible ? nil : task.dueTime.map { formatTime($0, hour12: hour12) }
            // What the page or the group says already is left out.
            let day = task.isFlexible && page != "/upcoming" ? describeRipeness(task, today: state.today, short: true) : isOverdue(task, today: state.today) || !["/today", "/upcoming"].contains(page) ? task.dueDate.map { formatDate($0, today: state.today) } : nil
            entry.due[task.id] = [day, time].compactMap { $0 }.joined(separator: " ")
            if content.showProject { entry.projects[task.id] = state.project(task.projectId)?.name }
        }
        return entry
    }
    let midnight = nextMidnight()
    return [shown(state, .now), shown(Overview(state.data, today: localDate(midnight)), midnight)]
}

private let example: Shown = {
    func task(_ id: String, _ text: String) -> Task { Task(id: id, projectId: "", content: text) }
    return Shown(date: .now, content: PageContent(title: "Today", groups: [.init(title: "", tasks: [task("1", "Water the plants"), task("2", "Call mom"), task("3", "Buy bread")])], empty: ""))
}()

// The one for today is for the account that was used last.

private struct TodayProvider: TimelineProvider {
    func placeholder(in context: Context) -> Shown { example }
    func getSnapshot(in context: Context, completion: @escaping @Sendable (Shown) -> Void) {
        let isPreview = context.isPreview
        Job { @MainActor in
            let now = await entries(nil, "/today", patience: 0)[0]
            completion(isPreview && now.account == nil ? example : now)
        }
    }
    func getTimeline(in context: Context, completion: @escaping @Sendable (Timeline<Shown>) -> Void) {
        Job { @MainActor in completion(Timeline(entries: await entries(nil, "/today", patience: 8), policy: .after(.now.addingTimeInterval(1800)))) }
    }
}

struct TodayWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "today", provider: TodayProvider()) { ListFace(shown: $0) }
            .configurationDisplayName("Today").description("What to do today.")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular, .accessoryCircular, .accessoryInline])
    }
}

// Others keep their account.

struct PageChoice: AppEntity {
    let id: String
    let title: String
    let account: String
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "List"
    static let defaultQuery = PageQuery()
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(title)", subtitle: "\(account)") }
    var key: String { String(id.prefix { $0 != " " }) }
    var page: String { String(id.drop { $0 != " " }.dropFirst()) }
}

struct PageQuery: EntityStringQuery {
    @MainActor private func all() async -> [PageChoice] {
        let accounts = Vault.load().filter { $0.session != nil }.sorted { a, _ in a.key == Home.current }
        var found: [PageChoice] = []
        for account in accounts {
            guard let state = await lookIn(account, Home.storage(account.key), userAgent: Device.userAgent, patience: 0) else { continue }
            func add(_ page: String, _ title: String) { found.append(PageChoice(id: "\(account.key) \(page)", title: title, account: accounts.count > 1 ? account.label(among: accounts) : "")) }
            add("/today", "Today")
            add("/upcoming", "Upcoming")
            add("/assigned", "Assigned to me")
            for project in state.activeProjects { add(project.isInbox ? "/inbox" : "/project/\(project.id)", project.name) }
            for label in state.labels { add("/label/\(label.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? label)", "@\(label)") }
        }
        return found
    }
    func entities(for ids: [String]) async -> [PageChoice] { await all().filter { ids.contains($0.id) } }
    func entities(matching text: String) async -> [PageChoice] { await all().filter { $0.title.localizedStandardContains(text) } }
    func suggestedEntities() async -> [PageChoice] { await all() }
}

struct ChooseList: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "List"
    static let description = IntentDescription("Choose what the widget shows.")
    @Parameter(title: "List") var list: PageChoice?
}

private struct ListProvider: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> Shown { example }
    func snapshot(for choice: ChooseList, in context: Context) async -> Shown { context.isPreview ? example : await show(choice, patience: 0)[0] }
    func timeline(for choice: ChooseList, in context: Context) async -> Timeline<Shown> { Timeline(entries: await show(choice, patience: 8), policy: .after(.now.addingTimeInterval(1800))) }
    private func show(_ choice: ChooseList, patience: TimeInterval) async -> [Shown] {
        guard let list = choice.list else { return [Shown(date: .now, hint: "Hold this widget to choose a list")] }
        return await entries(list.key, list.page, patience: patience)
    }
}

struct ListWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "list", intent: ChooseList.self, provider: ListProvider()) { ListFace(shown: $0) }
            .configurationDisplayName("List").description("A project, label or other list.")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
    }
}

/** Checks off a task without opening the app. */
struct CompleteTask: AppIntent {
    static let title: LocalizedStringResource = "Complete task"
    static let isDiscoverable = false
    @Parameter(title: "Account") var account: String
    @Parameter(title: "Task") var task: String
    @Parameter(title: "Due") var due: String?

    init() {}
    init(account: String, task: Task) { (self.account, self.task, due) = (account, task.id, task.occurrence) }

    @MainActor func perform() async throws -> some IntentResult {
        guard let known = Vault.load().first(where: { $0.key == account }) else { return .result() }
        let storage = Home.storage(account)
        try storage.leave(Errand(.complete(task, due: due)))
        // The widget shows it as done after this, whether or not it was sent.
        _ = await lookIn(known, storage, userAgent: Device.userAgent, patience: 4)
        WidgetCenter.shared.reloadAllTimelines()
        return .result()
    }
}

// How it looks.

private struct ListFace: View {
    @Environment(\.widgetFamily) private var family
    @Environment(\.colorScheme) private var scheme
    let shown: Shown

    private var tones: Palette {
        let page = palettes(shown.look, dark: shown.theme == "system" ? scheme == .dark : shown.theme == "dark", accent: shown.accent).page
        return shown.content?.tint.map { page.tinted($0) } ?? page
    }

    var body: some View {
        let link = shown.link(shown.page)
        switch family {
        case .accessoryInline: Label(summary, systemImage: "checkmark.circle").widgetURL(link).containerBackground(.clear, for: .widget)
        case .accessoryCircular:
            ZStack {
                AccessoryWidgetBackground()
                VStack(spacing: 0) {
                    Text("\(shown.content?.count ?? 0)").font(.title2.bold())
                    Text("today").font(.caption2)
                }
            }
            .accessibilityElement(children: .ignore).accessibilityLabel(summary).widgetURL(link).containerBackground(.clear, for: .widget)
        case .accessoryRectangular:
            VStack(alignment: .leading) {
                Text(summary).font(.headline)
                ForEach(shown.content?.groups.flatMap(\.tasks).prefix(2) ?? []) { Text($0.name).lineLimit(1) }
            }
            .frame(maxWidth: .infinity, alignment: .leading).widgetURL(link).containerBackground(.clear, for: .widget)
        default: full.widgetURL(link).containerBackground(Color(hex: tones.background), for: .widget)
        }
    }

    private var summary: String {
        guard let content = shown.content else { return "Wobbo" }
        return content.count == 0 ? content.empty : "\(content.count) \(content.count == 1 ? "task" : "tasks") today"
    }

    private enum Line: Identifiable {
        case header(String), task(Task)
        var id: String { switch self { case .header(let title): "header \(title)"; case .task(let task): task.id } }
    }

    private var full: some View {
        let lines = shown.content?.groups.flatMap { ($0.title.isEmpty ? [] : [Line.header($0.title)]) + $0.tasks.map(Line.task) } ?? []
        let room = family == .systemLarge ? 9 : 3
        return VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(shown.content?.title ?? "Wobbo").font(.headline).foregroundStyle(Color(hex: tones.accent)).lineLimit(1)
                Spacer(minLength: 4)
                if let content = shown.content, content.count > 0 { Text("\(content.count)").font(.subheadline).foregroundStyle(Color(hex: tones.muted)) }
                if family != .systemSmall, shown.account != nil { Link(destination: shown.link("/add\(shown.page)") ?? addLink) { Image(systemName: "plus.circle.fill").font(.title3).foregroundStyle(Color(hex: tones.accent)) }.accessibilityLabel("Add task") }
            }
            .padding(.bottom, 6)
            if lines.isEmpty {
                Text(shown.content?.empty ?? shown.hint).font(.subheadline).foregroundStyle(Color(hex: tones.muted)).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                // A header with nothing below it is of no use.
                ForEach(fitting(lines, room)) { line in
                    switch line {
                    case .header(let title): Text(title).font(.caption.bold()).foregroundStyle(Color(hex: tones.muted)).lineLimit(1).padding(.top, 4)
                    case .task(let task): row(task)
                    }
                }
                Spacer(minLength: 0)
            }
        }
        .foregroundStyle(Color(hex: tones.text))
    }

    private func fitting(_ lines: [Line], _ room: Int) -> [Line] {
        var fits = Array(lines.prefix(room))
        guard case .header = fits.last else { return fits }
        fits.removeLast()
        // Its first task takes that place, if there is one.
        if lines.count > room { fits.append(lines[room]) }
        return fits
    }

    private func row(_ task: Task) -> some View {
        let about = [shown.due[task.id] ?? "", family == .systemSmall ? "" : shown.projects[task.id] ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")
        let late = isOverdue(task, today: shown.today)
        return HStack(spacing: 8) {
            Button(intent: CompleteTask(account: shown.account?.key ?? "", task: task)) {
                Circle().strokeBorder(Color(hex: tones.priorities[min(4, max(1, task.priority)) - 1]), lineWidth: 1.6).frame(width: 18, height: 18).contentShape(Rectangle().inset(by: -6))
            }
            .buttonStyle(.plain).accessibilityLabel("Complete \(task.name)").disabled(shown.account == nil)
            Link(destination: shown.link("/task/\(task.id)") ?? addLink) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(task.name).font(.subheadline).lineLimit(1)
                    if !about.isEmpty { Text(about).font(.caption2).foregroundStyle(Color(hex: late ? tones.overdue : tones.muted)).lineLimit(1) }
                }
            }
            Spacer(minLength: 0)
        }
        .frame(height: 33)
    }
}

private let addLink = URL(string: "\(callbackScheme):/add")!

private struct AddProvider: TimelineProvider {
    struct Nothing: TimelineEntry { let date = Date.now }
    func placeholder(in context: Context) -> Nothing { Nothing() }
    func getSnapshot(in context: Context, completion: @escaping (Nothing) -> Void) { completion(Nothing()) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Nothing>) -> Void) { completion(Timeline(entries: [Nothing()], policy: .never)) }
}

struct AddWidget: Widget {
    private struct Face: View {
        @Environment(\.widgetFamily) private var family
        var body: some View {
            Group {
                if family == .accessoryCircular { ZStack { AccessoryWidgetBackground(); Image(systemName: "plus").font(.title2.bold()) } } else {
                    VStack(spacing: 10) {
                        Image(systemName: "plus.circle.fill").font(.system(size: 46)).foregroundStyle(Color("AccentColor", bundle: nil))
                        Text("Add task").font(.headline)
                    }
                }
            }
            .accessibilityElement(children: .ignore).accessibilityLabel("Add task").widgetURL(addLink).containerBackground(.background, for: .widget)
        }
    }
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "add", provider: AddProvider()) { _ in Face() }
            .configurationDisplayName("Add task").description("Write down something to do.").supportedFamilies([.systemSmall, .accessoryCircular])
    }
}

private extension Color {
    init(hex: String) {
        let value = UInt32(hex.trimmingCharacters(in: ["#"]), radix: 16) ?? 0
        self.init(red: Double(value >> 16 & 0xff) / 255, green: Double(value >> 8 & 0xff) / 255, blue: Double(value & 0xff) / 255)
    }
}
