import SwiftUI
import WobboCore

struct ReminderSettings: View {
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @Environment(\.scenePhase) private var phase
    @State private var on = false
    @State private var allowed = true
    /** While iOS asks for permission, which looks like leaving the app. */
    @State private var asking = false
    @State private var server: ServerNotifications.Status?

    var body: some View {
        let settings = space.state.settings
        func toggle(_ name: String, _ value: Bool) -> Binding<Bool> { Binding(get: { value }, set: { space.updateSettings([name: .bool($0)]) }) }
        return PageForm {
            Section {
                Toggle("Notifications on this iPhone", isOn: Binding(get: { on }, set: { value in
                    on = value
                    asking = true
                    Job {
                        allowed = await model.notifier.setOn(space.account, value)
                        asking = false
                    }
                }))
                if on, !allowed { Button("Allow them in the settings of iOS") { if let url = URL(string: UIApplication.openNotificationSettingsURLString) { UIApplication.shared.open(url) } } }
            } footer: {
                Footnote(on && !allowed ? "iOS doesn’t let Wobbo show notifications yet." : "Reminders for tasks work offline. The rest is checked now and then, when iOS allows it.")
            }
            ServerNotifications(status: $server)
            Section {
                Toggle("A task is due", isOn: toggle("notify_due", settings.notifyDue))
                if settings.notifyDue {
                    Picker("When to remind", selection: Binding(get: { settings.notifyBefore }, set: { space.updateSettings(["notify_before": JSON($0)]) })) {
                        ForEach([0: "At the time", 10: "10 minutes before", 30: "30 minutes before", 60: "An hour before", 120: "2 hours before", 1440: "A day before"].sorted { $0.key < $1.key }, id: \.key) { Text($0.value).tag($0.key) }
                    }
                }
                Toggle("My day starts", isOn: toggle("notify_overview", settings.notifyOverview))
                if settings.notifyOverview {
                    DatePicker("Time of the overview", selection: Binding(get: { toDate(space.state.today, settings.notifyOverviewAt) }, set: { space.updateSettings(["notify_overview_at": .string(localTime($0))]) }), displayedComponents: .hourAndMinute)
                }
                Toggle("Someone assigns a task to me", isOn: toggle("notify_assigned", settings.notifyAssigned))
                Toggle("Someone comments on my tasks", isOn: toggle("notify_comments", settings.notifyComments))
            } header: { Text("When") } footer: { Footnote("Assigned tasks include when it’s your turn, and when someone adds you to a project or makes you its owner. This is the same on all of your devices.") }
        }
        .loads("/me/notifications", into: $server)
        .navigationTitle("Reminders").navigationBarTitleDisplayMode(.inline)
        // Also after coming back from the settings of the system.
        .task(id: phase) {
            if asking { return }
            on = model.notifier.isOn(space.account)
            allowed = await model.notifier.isAllowed()
        }
    }
}
