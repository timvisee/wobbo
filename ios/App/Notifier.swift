// Notifications. What is due is planned ahead on the device. What others did is looked for when the
// system lets the app run in the background.

import BackgroundTasks
import SwiftUI
import UserNotifications
import WidgetKit
import WobboCore

@MainActor final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    static let refreshId = "com.timvisee.wobbo.sync"
    private let center = UNUserNotificationCenter.current()
    private let store = UserDefaults.standard
    private weak var model: AppModel?
    /** What is planned now, as nearly all changes make no difference for it. */
    private var planned: [Planned]?
    private struct Planned: Equatable {
        let account: String
        /** Only when there are others. */
        let name: String
        let reminder: Reminder
        var id: String { "\(account) \(reminder.id)" }
    }
    private var planning: Job<Void, Never>?
    private var soon: Job<Void, Never>?

    func start(_ model: AppModel) {
        self.model = model
        center.delegate = self
        let done = UNNotificationAction(identifier: "done", title: "Done"), later = UNNotificationAction(identifier: "later", title: "In an hour")
        let reply = UNTextInputNotificationAction(identifier: "reply", title: "Reply", textInputButtonTitle: "Send", textInputPlaceholder: "Comment")
        center.setNotificationCategories([
            UNNotificationCategory(identifier: "due", actions: [done, later], intentIdentifiers: []), UNNotificationCategory(identifier: "comment", actions: [reply], intentIdentifiers: []),
        ])
    }

    func isOn(_ account: Account) -> Bool { store.bool(forKey: "remind \(account.key)") }
    /** Returns whether the system allows it. */
    func setOn(_ account: Account, _ on: Bool) async -> Bool {
        let allowed = on ? (try? await center.requestAuthorization(options: [.alert, .sound])) ?? false : true
        store.set(on, forKey: "remind \(account.key)")
        planned = nil
        await plan()
        return allowed
    }
    func isAllowed() async -> Bool { [.authorized, .provisional, .ephemeral].contains(await center.notificationSettings().authorizationStatus) }

    /** Whoever signs in next shouldn't see anything of this account. */
    func forget(_ account: Account, signedOut: Bool) {
        soon?.cancel()
        planned = nil
        Job {
            func isTheirs(_ request: UNNotificationRequest) -> Bool { request.content.userInfo["account"] as? String == account.key }
            center.removePendingNotificationRequests(withIdentifiers: await center.pendingNotificationRequests().filter(isTheirs).map(\.identifier))
            center.removeDeliveredNotifications(withIdentifiers: await center.deliveredNotifications().map(\.request).filter(isTheirs).map(\.identifier))
        }
        for name in ["planned", "seen"] + (signedOut ? ["remind"] : []) { store.removeObject(forKey: "\(name) \(account.key)") }
    }

    // What is due.

    func planSoon() {
        soon?.cancel()
        soon = Job {
            try? await Job.sleep(for: .seconds(1))
            if !Job.isCancelled { await plan() }
        }
    }

    /** One after the other, as the system answers later. */
    func plan() async {
        let before = planning
        let next = Job {
            await before?.value
            await planNow()
        }
        planning = next
        await next.value
    }

    private func planNow() async {
        guard let model else { return }
        let now = Date(), spaces = model.signedIn.filter { !$0.isEmpty }
        var wanted: [Planned] = []
        for space in spaces where isOn(space.account) {
            let account = space.account, key = "planned \(account.key)"
            // Those of which the moment passed were told by the system.
            let told = (store.dictionary(forKey: key) as? [String: Double] ?? [:]).filter { $0.value <= now.timeIntervalSince1970 && $0.value > now.timeIntervalSince1970 - 30 * 86400 }
            let theirs = reminders(space.state, after: now, told: Set(told.keys))
            store.set(told.merging(theirs.map { ($0.id, $0.at.timeIntervalSince1970) }) { $1 }, forKey: key)
            wanted += theirs.map { Planned(account: account.key, name: spaces.count > 1 ? account.email : "", reminder: $0) }
        }
        // There is only room for so many from one app.
        wanted = Array(wanted.sorted { ($0.reminder.at, $0.id) < ($1.reminder.at, $1.id) }.prefix(mostReminders))
        for space in spaces { await tidy(space) }
        guard wanted != planned else { return }
        let waiting = await center.pendingNotificationRequests().map(\.identifier).filter { !$0.hasPrefix("later ") }
        let ids = Set(wanted.map(\.id))
        center.removePendingNotificationRequests(withIdentifiers: waiting.filter { !ids.contains($0) })
        var failed: Set<String> = []
        for each in wanted where planned == nil || planned?.contains(each) == false {
            var parts = gregorian.dateComponents([.year, .month, .day, .hour, .minute, .second], from: each.reminder.at)
            // Or the system reads the year in the calendar of the device, which can be another one.
            parts.calendar = gregorian
            do { try await center.add(UNNotificationRequest(identifier: each.id, content: content(each.reminder, account: each.account, name: each.name), trigger: UNCalendarNotificationTrigger(dateMatching: parts, repeats: false))) } catch { failed.insert(each.id) }
        }
        // The rest is tried again, such as once the system allows them.
        planned = wanted.filter { !failed.contains($0.id) }
    }

    private func content(_ reminder: Reminder, account: String, name: String) -> UNNotificationContent {
        let content = UNMutableNotificationContent()
        content.title = reminder.title
        content.subtitle = name
        content.body = reminder.body
        content.userInfo = ["account": account]
        content.sound = .default
        if let task = reminder.taskId {
            content.categoryIdentifier = "due"
            content.threadIdentifier = "due"
            content.userInfo = ["account": account, "task": task, "due": reminder.due ?? ""]
        }
        return content
    }

    /** What was done in the app or by someone else needs no attention anymore. */
    private func tidy(_ space: Space) async {
        let state = space.state, account = space.account.key
        func isOver(_ content: UNNotificationContent) -> Bool {
            guard content.categoryIdentifier == "due", content.userInfo["account"] as? String == account, let id = content.userInfo["task"] as? String else { return false }
            guard let task = state.task(id), !task.isDone else { return true }
            // A repeating one moves on to its next time.
            return task.dueAt != content.userInfo["due"] as? String
        }
        center.removeDeliveredNotifications(withIdentifiers: await center.deliveredNotifications().map(\.request).filter { isOver($0.content) }.map(\.identifier))
        center.removePendingNotificationRequests(withIdentifiers: await center.pendingNotificationRequests().filter { $0.identifier.hasPrefix("later ") && isOver($0.content) }.map(\.identifier))
    }

    // What others did.

    /** The system decides when, which can take hours. */
    static func scheduleRefresh() {
        let request = BGAppRefreshTaskRequest(identifier: refreshId)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }

    func refresh() async {
        Self.scheduleRefresh()
        guard let model else { return }
        await model.synchronizeAll()
        for space in model.signedIn where isOn(space.account) { await lookForNotices(space) }
        await plan()
        WidgetCenter.shared.reloadAllTimelines()
    }

    private func lookForNotices(_ space: Space) async {
        let key = "seen \(space.account.key)"
        guard let (notices, seen) = await space.newNotices(since: store.string(forKey: key)) else { return }
        store.set(seen, forKey: key)
        for notice in notices {
            let content = UNMutableNotificationContent()
            content.title = notice.title
            content.body = notice.text
            content.sound = .default
            content.threadIdentifier = "others"
            if notice.kind == "comment" { content.categoryIdentifier = "comment" }
            content.userInfo = ["account": space.account.key, "task": notice.taskId ?? "", "project": notice.projectId]
            try? await center.add(UNNotificationRequest(identifier: "notice \(space.account.key) \(notice.id)", content: content, trigger: nil))
        }
    }

    // What is chosen in a notification, also without opening the app.

    // Not the `async` ones, as those answer the system outside of the main thread, which ends the app.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) { done([.banner, .list, .sound]) }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        nonisolated(unsafe) let done = done
        let request = response.notification.request, info = request.content.userInfo
        let action = response.actionIdentifier, text = (response as? UNTextInputNotificationResponse)?.userText
        let account = info["account"] as? String ?? "", task = info["task"] as? String ?? "", due = info["due"] as? String, project = info["project"] as? String ?? ""
        let id = request.identifier, title = request.content.title, name = request.content.subtitle, body = request.content.body
        Job { @MainActor in
            await act(action, account: account, text: text, task: task, due: due, project: project, request: id, title: title, name: name, body: body)
            done()
        }
    }

    private func act(_ action: String, account: String, text: String?, task id: String, due: String?, project: String, request: String, title: String, name: String, body: String) async {
        guard let space = model?.space(of: account) else { return }
        switch action {
        case UNNotificationDefaultActionIdentifier:
            model?.show(account)
            model?.target = !id.isEmpty ? .route(.task(id)) : !project.isEmpty ? .route(.project(project)) : .today
        case "later":
            let again = content(Reminder(id: request, at: Date(), title: title, body: body, taskId: id, due: due), account: account, name: name)
            try? await center.add(UNNotificationRequest(identifier: "later \(account) \(id)", content: again, trigger: UNTimeIntervalNotificationTrigger(timeInterval: 3600, repeats: false)))
        case "done":
            space.updateToday()
            // It may have been done elsewhere, and then its next time is another one.
            if let task = space.state.task(id), !task.isDone, task.dueAt == due { space.complete(task) }
            await send(space)
        case "reply":
            let text = text?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if text.isEmpty { return }
            space.addComment(taskId: id, text)
            await send(space)
        default: break
        }
    }

    private func send(_ space: Space) async {
        // Nobody is there to undo it.
        if let message = space.message, UIApplication.shared.applicationState != .active { space.dismissMessage(message) }
        await space.settle()
        await finishing { await space.synchronize() }
        await plan()
        Self.scheduleRefresh()
    }
}

/** Some more time from the system for something that was started. */
@MainActor func finishing(_ work: @MainActor () async -> Void) async {
    let app = UIApplication.shared
    var id = UIBackgroundTaskIdentifier.invalid
    func finish() {
        if id != .invalid { app.endBackgroundTask(id) }
        id = .invalid
    }
    id = app.beginBackgroundTask { finish() }
    await work()
    finish()
}
