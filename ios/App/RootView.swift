import SwiftUI
import WobboCore

struct RootView: View {
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @State private var adding: NewTask?
    @State private var selection = Selection()
    /** Telling about a problem. */
    @State private var isTelling = false
    @State private var page: Tab
    @State private var trouble = Trouble()
    @State private var opener = Act<NewTask>()
    @State private var opening = Act<Route>()
    /** What is open in each tab. */
    @State private var paths: [Tab: [Route]]

    enum Tab { case today, upcoming, browse, search }

    /** Begins at the page that someone chose, unless there is something else to show. */
    init(_ state: Overview, isAsked: Bool) {
        let home = isAsked ? "" : state.settings.home
        _page = State(initialValue: home == "upcoming" ? .upcoming : .today)
        _paths = State(initialValue: home == "inbox" ? [.today: state.data.inbox.map { [.project($0.id)] } ?? []] : [:])
    }

    // With only what they need, as they would keep this view and themselves around otherwise.
    private var adds: Act<NewTask> { opener.does { [adding = $adding] in adding.wrappedValue = $0 } }
    private var opens: Act<Route> { opening.does { [paths = $paths, page = $page] in paths.wrappedValue[page.wrappedValue, default: []].append($0) } }

    var body: some View {
        TabView(selection: $page) {
            tab(.today, "Today", "star") { TodayView() }
            tab(.upcoming, "Upcoming", "calendar") { UpcomingView() }
            tab(.browse, "Browse", "list.bullet") { BrowseView() }
            tab(.search, "Search", "magnifyingglass") { SearchView() }
        }
        // Here, as switching between tabs would start the wait over.
        .background { TroubleWatch(trouble: trouble) }
        .environment(\.add, adds).environment(selection).environment(\.calendar, space.state.calendar)
        .onChange(of: page) { selection.clear() }
        .onChange(of: model.target, initial: true) { _, target in
            guard let target, model.space === space else { return }
            let wasAdding = adding != nil
            adding = nil
            // Anything else that is open would stay in front of it.
            let others = !wasAdding && closeSheets()
            switch target {
            case .add(let new): Job {
                // Not while the other one is still going away.
                if others || wasAdding { try? await Job.sleep(for: .milliseconds(500)) }
                adding = new
            }
            case .upcoming: page = .upcoming
            case .search: page = .search
            case .today: (page, paths[.today]) = (.today, [])
            case .route(let route): (page, paths[.today]) = (.today, [route])
            }
            // Something else can have been asked for in the meantime.
            if model.target == target { model.target = nil }
        }
        .sheet(item: $adding) { QuickAddSheet(new: $0).environment(\.add, adds).environment(\.open, opens).environment(\.calendar, space.state.calendar) }
        .themed(space.state.settings.look, accent: space.state.accent)
        .alert("Something wasn’t saved", isPresented: $isTelling, presenting: space.problems.first) { problem in
            if let content = problem.content {
                Button("Copy what you wrote") {
                    UIPasteboard.general.string = content
                    space.dismiss(problem)
                }
            }
            Button("OK", role: .cancel) { space.dismiss(problem) }
        } message: { Text($0.text) }
        // One after the other, as the next can't show up while the previous goes away.
        .task(id: "\(space.problems.first?.id ?? 0) \(adding == nil)") {
            guard !space.problems.isEmpty, adding == nil else { return }
            try? await Job.sleep(for: .milliseconds(500))
            if !Job.isCancelled { isTelling = true }
        }
    }

    /** Returns whether there were any. */
    private func closeSheets() -> Bool {
        let roots = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow?.rootViewController }
        let open = roots.filter { $0.presentedViewController != nil }
        for root in open { root.dismiss(animated: true) }
        return !open.isEmpty
    }

    private func tab(_ tab: Tab, _ title: String, _ icon: String, @ViewBuilder _ content: () -> some View) -> some View {
        Pages(path: Binding(get: { paths[tab] ?? [] }, set: { paths[tab] = $0 }), content: content)
            // Above the tab bar, on every page.
            .overlay(alignment: .bottom) { if page == tab { VStack(spacing: 8) { MessageNote(); ConnectionNote(trouble: trouble) }.padding(.bottom, 58) } }
            .tabItem { Label(title, systemImage: icon) }
            .badge(tab == .browse ? space.state.data.unread.count : 0)
            .tag(tab)
    }
}

/** What just happened, and how to undo it. */
struct MessageNote: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space

    var body: some View {
        ZStack {
            if let message = space.message {
                HStack(spacing: 14) {
                    Text(message.text).type(.subheadline).lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
                    if let undo = message.undo {
                        Button("Undo") {
                            withAnimation {
                                space.dismissMessage(message)
                                undo()
                            }
                        }
                        .type(.subheadline, .bold).foregroundStyle(.tint)
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 12)
                .foregroundStyle(message.isError ? tones.danger : tones.text)
                .background(tones.raised, in: .rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(tones.line, lineWidth: 1) }.shadow(color: .black.opacity(0.12), radius: 10, y: 3)
                .padding(.horizontal, 16)
                .transition(still ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                .id(message.id)
                .task(id: message.id) {
                    AccessibilityNotification.Announcement(message.text).post()
                    // Finding the button takes longer that way.
                    let isSlow = UIAccessibility.isVoiceOverRunning || UIAccessibility.isSwitchControlRunning
                    try? await Job.sleep(for: .seconds(message.undo == nil ? 4 : isSlow ? 40 : 7))
                    if !Job.isCancelled { space.dismissMessage(message) }
                }
            }
        }
        .animation(.snappy, value: space.message?.id)
    }
}

extension Connection {
    /** What keeps changes from being sent. */
    fileprivate var trouble: String? {
        let waiting = waiting == 0 ? "" : waiting == 1 ? ", 1 change waits" : ", \(waiting) changes wait"
        if full { return "This iPhone is full. Keep Wobbo open until your changes are sent" }
        if let closed = closed { return closed }
        if let stuck = stuck { return "The server can’t save \(stuck.name.map { "“\($0)”" } ?? "a change"). Trying again" }
        if blocked { return "Something asks to sign in before Wobbo can reach your server" }
        return online ? nil : "Offline\(waiting)"
    }
}

/** What is wrong with the connection, once that takes a moment. */
@MainActor @Observable private final class Trouble { var shown: String? }

/** On its own, as the connection changes with everything that is sent and that would draw all pages again. */
private struct TroubleWatch: View {
    @Environment(Space.self) private var space
    let trouble: Trouble

    var body: some View {
        let now = space.connection.trouble
        Color.clear.accessibilityHidden(true).task(id: now) {
            if trouble.shown == nil, now != nil { try? await Job.sleep(for: .seconds(2)) }
            guard !Job.isCancelled else { return }
            // Not again for each change that waits.
            if trouble.shown == nil, let now { AccessibilityNotification.Announcement(now).post() }
            trouble.shown = now
        }
    }
}

/** Says so. A short interruption isn't mentioned. */
private struct ConnectionNote: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    let trouble: Trouble
    @State private var skipping = false

    var body: some View {
        let shown = trouble.shown
        ZStack {
            if let shown {
                HStack {
                    Label(shown, systemImage: "wifi.slash").type(.caption).lineLimit(2)
                    if space.connection.stuck != nil, space.connection.attempts > 3 { Button("Skip") { skipping = true }.type(.caption, .bold) }
                }
                .padding(.horizontal, 12).padding(.vertical, 6).foregroundStyle(tones.text).background(tones.raised, in: .capsule).overlay { Capsule().strokeBorder(tones.line, lineWidth: 1) }.shadow(color: .black.opacity(0.1), radius: 6, y: 2).padding(.horizontal, 24)
                .transition(still ? .opacity : .move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy, value: shown)
        .alert(space.connection.stuck?.name.map { "Skip the change to “\($0)”?" } ?? "Skip this change?", isPresented: $skipping) {
            Button("Skip change", role: .destructive) { Job { await space.skipStuck() } }
            Button("Cancel", role: .cancel) {}
        } message: { Text("It’s lost then, so that the rest can be saved.") }
    }
}

/** The button to add a task, in the corner of a page. */
struct AddButton: ViewModifier {
    @Environment(\.add) private var add
    let new: NewTask

    func body(content: Content) -> some View {
        content.toolbar {
            ToolbarItem(placement: .primaryAction) { Button("Add task", systemImage: "plus") { add(new) }.accessibilityIdentifier("add") }
        }
    }
}
extension View {
    func adds(_ new: NewTask) -> some View { modifier(AddButton(new: new)) }
}
