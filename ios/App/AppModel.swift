// The accounts on this device, and what the system tells the app.

import Network
import Observation
import SwiftUI
import WidgetKit
import WobboCore

@MainActor @Observable
final class AppModel {
    private(set) var accounts: [Account] = []
    /** The one that is open. Nothing when they have to sign in first. */
    private(set) var space: Space?
    /** Someone who has to sign in again, as their session ended. */
    private(set) var ended: Account?
    /** Changes of theirs that were not sent. */
    private(set) var unsent = 0
    /** Signing in to another account. */
    var isAdding = false
    /** What a notification or link asks for. */
    var target: Target?
    /** Of all accounts, by their key. */
    @ObservationIgnored private var spaces: [String: Space] = [:]
    @ObservationIgnored let notifier = Notifier()
    @ObservationIgnored private let monitor = NWPathMonitor()
    @ObservationIgnored private var isActive = false
    @ObservationIgnored private var refreshing: Job<Void, Never>?

    init() {
        notifier.start(self)
        #if DEBUG
        // To start signed in, such as for pictures.
        let given = ProcessInfo.processInfo.environment
        if let server = given["WOBBO_SERVER"], let session = given["WOBBO_SESSION"] {
            Job { if let (account, data) = try? await Api.signedIn(server: server, session: session, userAgent: Device.userAgent) { try? start(account, data) } }
        }
        #endif
        accounts = Vault.load()
        for account in accounts { spaces[account.key] = make(account) }
        if let first = accounts.first(where: { $0.key == Home.current }) ?? next { show(first.key) }
        monitor.pathUpdateHandler = { [weak self] path in
            if path.status == .satisfied { Job { @MainActor in self?.signedIn.forEach { if $0 === self?.space || $0.hasChanges { $0.synchronizeSoon() } } } }
        }
        monitor.start(queue: .main)
    }

    /** All that are signed in. */
    var signedIn: [Space] { accounts.compactMap { $0.session == nil ? nil : spaces[$0.key] } }
    func space(of key: String) -> Space? { signedIn.first { $0.account.key == key } }
    private var next: Account? { accounts.first { $0.session != nil } ?? accounts.first }

    private func make(_ account: Account, _ data: Snapshot? = nil) -> Space {
        let space = Space(account, storage: Home.storage(account.key), userAgent: Device.userAgent, data: data)
        space.onAccount = { [weak self] in self?.keep($0) }
        space.onState = { [weak self] in
            self?.notifier.planSoon()
            self?.refreshWidgets()
        }
        space.onSignedOut = { [weak self, weak space] in
            guard let self, let space else { return }
            guard !space.isOver else {
                Job { await self.remove(space.account.key) }
                return
            }
            keep(space.account)
            notifier.forget(space.account, signedOut: false)
            if self.space === space { show(space.account.key) }
        }
        return space
    }

    private func keep(_ account: Account) {
        try? Vault.save(account)
        accounts = accounts.map { $0.key == account.key ? account : $0 }
    }

    /** Open another account. */
    func show(_ key: String) {
        guard let next = spaces[key] else { return }
        if space !== next { space?.rest() }
        Home.current = key
        if next.account.session == nil { (space, ended, unsent) = (nil, next.account, next.connection.waiting) } else {
            (space, ended) = (next, nil)
            if isActive { next.listen() }
        }
        refreshWidgets()
    }

    func start(_ account: Account, _ data: Snapshot) throws {
        try Vault.save(account)
        if let known = spaces[account.key] { known.signedIn(account, data) } else { spaces[account.key] = make(account, data) }
        accounts = accounts.filter { $0.key != account.key } + [account]
        isAdding = false
        show(account.key)
    }

    /** Also forgets what was not sent yet. */
    func remove(_ key: String) async {
        guard let gone = spaces.removeValue(forKey: key) else { return }
        Vault.remove(key)
        Drafts.clear(key)
        notifier.forget(gone.account, signedOut: true)
        accounts.removeAll { $0.key == key }
        if space === gone || ended?.key == key {
            (space, ended) = (nil, nil)
            Home.current = nil
            if let next { show(next.key) }
        }
        await gone.signOut()
        refreshWidgets()
    }

    /** From a widget, or “Open in the app” on the website. */
    func open(_ url: URL) {
        if url.scheme == callbackScheme, url.path == "/add" { return target = .add(NewTask()) }
        guard let link = PageLink(url) else { return }
        guard let account = link.account(in: accounts, current: Home.current) else {
            UserDefaults.standard.set(link.server, forKey: "server")
            return isAdding = true
        }
        isAdding = false
        show(account.key)
        guard let space else { return }
        target = Target(link.page, space.state)
    }

    /** Do what widgets and the share sheet couldn't send. */
    private func runErrands() {
        for space in signedIn {
            let storage = Home.storage(space.account.key)
            for errand in storage.errands() where !space.isEmpty {
                space.perform(errand)
                if let message = space.message { space.dismissMessage(message) }
                // It has to be somewhere when the app closes.
                if !space.connection.full { storage.finish(errand) }
            }
        }
    }

    /** They read what is stored, so not before that is done. */
    private func refreshWidgets() {
        refreshing?.cancel()
        refreshing = Job {
            try? await Job.sleep(for: .seconds(1))
            if Job.isCancelled { return }
            await space?.settle()
            WidgetCenter.shared.reloadAllTimelines()
        }
    }

    /** Send and load everything, in the background. */
    func synchronizeAll() async {
        runErrands()
        for space in signedIn {
            space.updateToday()
            await space.synchronize()
            await space.settle()
        }
    }

    func changed(_ phase: ScenePhase) {
        if phase == .active {
            isActive = true
            runErrands()
            space?.listen()
            for other in signedIn where other !== space { other.synchronizeSoon() }
            space?.shareTimezone()
            notifier.planSoon()
        }
        if phase == .background {
            isActive = false
            space?.rest()
            Notifier.scheduleRefresh()
            // Some more time to send what was just changed.
            Job {
                await finishing {
                    for space in signedIn where space.hasChanges {
                        space.releaseChanges()
                        await space.synchronize()
                    }
                    await notifier.plan()
                    for space in signedIn { await space.settle() }
                    WidgetCenter.shared.reloadAllTimelines()
                }
            }
        }
    }
}

/** Where to go in the app. */
enum Target: Equatable {
    case today, upcoming, add(NewTask), search, route(Route)

    /** By a path on the website. What the app doesn't have opens the first page. */
    @MainActor init(_ page: String, _ state: Overview) {
        let parts = page.split(separator: "/").map { String($0).removingPercentEncoding ?? "" }
        switch (parts.first, parts.count) {
        case ("task", 2): self = .route(.task(parts[1]))
        case ("project", 2): self = .route(.project(parts[1]))
        case ("inbox", 1): self = state.activeProjects.first(where: \.isInbox).map { .route(.project($0.id)) } ?? .today
        case ("label", 2): self = .route(.label(parts[1]))
        case ("assigned", 1): self = .route(.assigned)
        case ("waiting", 1): self = .route(.waiting)
        case ("completed", 1): self = .route(.completed)
        case ("plan", 1): self = .route(.plan)
        case ("statistics", 1): self = .route(.statistics)
        case ("notices", 1): self = .route(.notices)
        case ("activity", 1): self = .route(.activity(nil))
        case ("trash", 1): self = .route(.trash)
        case ("upcoming", 1): self = .upcoming
        // For the list that comes after it.
        case ("add", _):
            let isDay = parts.count == 2 && parts[1] == "today", id = parts.last ?? ""
            self = .add(NewTask(projectId: parts.contains("project") && state.project(id) != nil ? id : nil, dueDate: isDay ? state.today : nil, label: parts.count == 3 && parts[1] == "label" ? id : nil, assigneeId: parts.count == 2 && id == "assigned" ? state.me : nil))
        case ("search", 1): self = .search
        case ("settings", _): self = .route(["general": .general, "appearance": .appearance, "reminders": .reminders, "features": .features, "labels": .labels, "templates": .templates, "account": .account, "data": .data, "tips": .tips, "about": .about][parts.count > 1 ? parts[1] : ""] ?? .settings)
        default: self = .today
        }
    }
}
