import SwiftUI
import WidgetKit
import WobboCore

@main
struct WobboApp: App {
    @State private var model = AppModel()
    @UIApplicationDelegateAdaptor private var delegate: AppDelegate
    @AppStorage("theme") private var theme = "system"
    @State private var isSystemDark = UIScreen.main.traitCollection.userInterfaceStyle == .dark
    @Environment(\.scenePhase) private var phase

    private var isNight: Bool { theme == "dark" || (theme != "light" && isSystemDark) }
    /** Of what is on screen. */
    private var isDark: Bool { model.space.map { Theme.of($0.state.settings.look, dark: isNight, accent: $0.state.accent).page.dark } ?? isNight }

    var body: some Scene {
        WindowGroup {
            Group {
                if let space = model.space { RootView(space.state, isAsked: model.target != nil).environment(space).id(space.account.key) } else { WelcomeView() }
            }
            .sheet(isPresented: Binding(get: { model.isAdding }, set: { model.isAdding = $0 })) { WelcomeView() }
            .environment(model)
            .onOpenURL { model.open($0) }
            .onAppear { Shortcuts.shared.open = { model.target = $0 } }
            .environment(\.isNight, isNight).background(WindowStyle(isDark: isDark, isSystemDark: $isSystemDark).accessibilityHidden(true))
            .onChange(of: phase, initial: true) { _, phase in model.changed(phase) }
            .onChange(of: theme, initial: true) {
                guard Home.theme != theme else { return }
                Home.theme = theme
                WidgetCenter.shared.reloadAllTimelines()
            }
        }
        .backgroundTask(.appRefresh(Notifier.refreshId)) { await model.notifier.refresh() }
    }
}

/** What someone picked after holding the icon. It can arrive before there is anything to show. */
@MainActor final class Shortcuts {
    static let shared = Shortcuts()
    private var waiting: Target?
    var open: ((Target) -> Void)? { didSet { if let waiting { open?(waiting) }; waiting = nil } }

    func run(_ item: UIApplicationShortcutItem) {
        let targets: [String: Target] = ["add": .add(NewTask()), "search": .search, "today": .today]
        guard let target = targets[item.type] else { return }
        if let open { open(target) } else { waiting = target }
    }
}

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        if let item = options.shortcutItem { Shortcuts.shared.run(item) }
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }
}

final class SceneDelegate: NSObject, UIWindowSceneDelegate {
    func windowScene(_ scene: UIWindowScene, performActionFor item: UIApplicationShortcutItem) async -> Bool {
        Shortcuts.shared.run(item)
        return true
    }
}
