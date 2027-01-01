import SwiftUI
import WobboCore

@main
struct WobboApp: App {
    @State private var model = AppModel()
    @AppStorage("theme") private var theme = "system"
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Group {
                if let space = model.space { RootView().environment(space).id(space.account.key) } else { WelcomeView() }
            }
            .sheet(isPresented: Binding(get: { model.isAdding }, set: { model.isAdding = $0 })) { WelcomeView() }
            .environment(model)
            .onOpenURL { model.open($0) }
            .preferredColorScheme(theme == "light" ? .light : theme == "dark" ? .dark : nil)
            .onChange(of: phase, initial: true) { _, phase in model.changed(phase) }
        }
        .backgroundTask(.appRefresh(Notifier.refreshId)) { await model.notifier.refresh() }
    }
}
