import SwiftUI
import WobboCore

@main
struct WobboApp: App {
    @State private var model = AppModel()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Group {
                if let space = model.space { RootView().environment(space).id(space.account.key) } else { WelcomeView() }
            }
            .environment(model)
            .onChange(of: phase, initial: true) { _, phase in model.changed(phase) }
        }
        .backgroundTask(.appRefresh(Notifier.refreshId)) { await model.notifier.refresh() }
    }
}
