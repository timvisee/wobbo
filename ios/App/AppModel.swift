// The account that is open, and what the system tells the app.

import Network
import Observation
import SwiftUI
import WobboCore

// Ours is something to do, and not something that runs.
typealias Task = WobboCore.Task

@MainActor @Observable
final class AppModel {
    private(set) var space: Space?
    /** Someone who has to sign in again, as their session ended. */
    private(set) var ended: Account?
    /** Changes of theirs that were not sent. */
    private(set) var unsent = 0
    /** What a notification or link asks for. */
    var target: Target?
    @ObservationIgnored let notifier = Notifier()
    @ObservationIgnored private let monitor = NWPathMonitor()

    init() {
        notifier.start(self)
        #if DEBUG
        // To start signed in, such as for pictures.
        let given = ProcessInfo.processInfo.environment
        if let server = given["WOBBO_SERVER"], let session = given["WOBBO_SESSION"] {
            Job { if let (account, data) = try? await Api.signedIn(server: server, session: session, userAgent: Device.userAgent) { try? start(account, data) } }
            return
        }
        #endif
        if let account = Vault.load() {
            let space = open(account)
            if account.session == nil { leave(space) } else { self.space = space }
        }
        monitor.pathUpdateHandler = { [weak self] path in
            if path.status == .satisfied { Job { @MainActor in self?.space?.synchronizeSoon() } }
        }
        monitor.start(queue: .main)
    }

    private func open(_ account: Account, _ data: Snapshot? = nil) -> Space {
        let folder = URL.applicationSupportDirectory.appending(path: "accounts/\(account.key)")
        let space = Space(account, storage: Storage(folder: folder), userAgent: Device.userAgent, data: data)
        space.onAccount = { try? Vault.save($0) }
        space.onState = { [weak self] in self?.notifier.planSoon() }
        space.onSignedOut = { [weak self, weak space] in
            guard let self, let space else { return }
            try? Vault.save(space.account)
            leave(space)
        }
        return space
    }

    private func leave(_ space: Space) {
        notifier.forget(space.account, signedOut: false)
        ended = space.account
        unsent = space.connection.waiting
        self.space = nil
    }

    func start(_ account: Account, _ data: Snapshot) throws {
        try Vault.save(account)
        // Someone else signed in, so what the other one left here goes.
        if let ended, ended.key != account.key { try? FileManager.default.removeItem(at: .applicationSupportDirectory.appending(path: "accounts/\(ended.key)")) }
        ended = nil
        space = open(account, data)
        space?.listen()
    }

    func signOut() async {
        guard let space else { return }
        Vault.clear()
        notifier.forget(space.account, signedOut: true)
        self.space = nil
        await space.signOut()
    }

    func changed(_ phase: ScenePhase) {
        guard let space else { return }
        if phase == .active {
            space.listen()
            space.shareTimezone()
            notifier.planSoon()
        }
        if phase == .background {
            space.rest()
            Notifier.scheduleRefresh()
            // Some more time to send what was just changed.
            Job {
                await finishing {
                    if space.hasChanges { await space.synchronize() }
                    await notifier.plan()
                    await space.settle()
                }
            }
        }
    }
}

/** Where to go in the app. */
enum Target: Equatable { case task(String), project(String), today }

enum Device {
    /** What the server shows in the list of devices, see `web/src/lib/device.ts`. */
    static let userAgent: String = {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        let system = ProcessInfo.processInfo.operatingSystemVersion
        return "Wobbo/\(version) (iOS \(system.majorVersion).\(system.minorVersion); iPhone)"
    }()
}
