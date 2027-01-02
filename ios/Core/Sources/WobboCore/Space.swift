// Everything of one account, kept in sync with its server. See `web/src/lib/sync.svelte.ts`.
//
// Changes are applied to the local state right away and put in a queue, which is
// stored on the device. The queue is sent to the server in order, whenever it can
// be reached. Once it is empty, the state is loaded from the server again to pick
// up changes by others. The server handles changes that are sent twice.

import Foundation
import Observation

/** Ours is something to do. */
public typealias Job = _Concurrency.Task

public struct Connection: Sendable, Equatable {
    public var online = true
    /** Number of changes that were not sent yet. */
    public var waiting = 0
    /** Whether the latest state was loaded since opening the app. */
    public var loaded = false
    /** Increases when something may have changed elsewhere, for what isn't part of the state. */
    public var loads = 0
    /** Something between us and the server wants people to sign in first. */
    public var blocked = false
    /** The server can be reached, but fails to save this change. */
    public var stuck: Change?
    public internal(set) var attempts = 0
    /** Changes don't fit on the device, so they are only kept while the app is open. */
    public var full = false
    /** What people should know while the server is closed for maintenance. */
    public var closed: String?
}

/** Something to tell for a moment. */
@MainActor public final class Message: Identifiable {
    public let text: String
    public let isError: Bool
    public let undo: (() -> Void)?
    init(_ text: String, error: Bool = false, undo: (() -> Void)? = nil) {
        self.text = text
        isError = error
        self.undo = undo
    }
}

/** A change for the server, and how to make the same one here. */
struct Step {
    let method: String
    let path: String
    var body: Fields?
    var name: String?
    let apply: (Snapshot) -> Snapshot
}

@MainActor @Observable public final class Space {
    public private(set) var account: Account
    public private(set) var state: Overview { didSet { onState() } }
    private var link = Connection()
    /** Everything that shows this is drawn again for each new one, so only when something is different. */
    public private(set) var connection: Connection { get { link } set { if link != newValue { link = newValue } } }
    public private(set) var problems: [Problem]
    public private(set) var message: Message?
    /** Completed tasks that were deleted. Those are not part of the state, so lists leave these out. */
    public internal(set) var gone: Set<String> = []

    /** By project, see `Origin`. */
    public private(set) var origins: [String: Origin] = [:]
    func setOrigin(_ projectId: String, _ origin: Origin?) {
        origins[projectId] = origin
        if !removed { try? storage.save("origins", JSONEncoder().encode(origins)) }
        updateDrafts()
    }
    /** Also when that is on another device. */
    public func origin(of projectId: String) -> Origin? {
        origins[projectId] ?? state.project(projectId)?.editing.map { Origin(template: $0.template, day: $0.day, editing: true, given: $0.given) }
    }
    private func updateDrafts() { state = Overview(state.data, today: state.today, drafts: Set(origins.filter(\.value.editing).keys)) }

    /** The session ended. Changes that were not sent stay until the next one. */
    @ObservationIgnored public var onSignedOut: () -> Void = {}
    /** Something about the account itself is different. */
    @ObservationIgnored public var onAccount: (Account) -> Void = { _ in }

    /** The tasks or anything else may be different. */
    @ObservationIgnored public var onState: () -> Void = {}

    @ObservationIgnored private let storage: Storage
    @ObservationIgnored private let userAgent: String
    @ObservationIgnored private let transport: any Transport
    @ObservationIgnored private var queue: Queue
    /** Changes that the server hears about later, as those can still be undone. After closing the app they are sent like any other. */
    @ObservationIgnored private var held: Set<Int64> = []
    /** The first one to send. */
    private var next: Change? { queue.changes.first { !held.contains($0.id) } }
    /** Increases with every local change, to recognize outdated responses. */
    @ObservationIgnored private var revision = 0
    /** What the server called the state that is shown, unless it changed here since. */
    @ObservationIgnored private var tag: String?
    /** Nothing may be stored again after that. */
    @ObservationIgnored private var removed = false

    var api: Api { Api(server: account.server, session: account.session, userAgent: userAgent, transport: transport) }
    /** Going through the tasks of today. */
    @ObservationIgnored public private(set) lazy var planning = Planning(self)
    public var isEmpty: Bool { state.user == nil }
    public var hasChanges: Bool { !queue.changes.isEmpty }

    /** Starts from what is on the device. With `data` that is right from the server, such as after signing in, that counts instead. */
    public init(_ account: Account, storage: Storage, userAgent: String, data: Snapshot? = nil, transport: any Transport = Network()) {
        self.account = account
        self.storage = storage
        self.userAgent = userAgent
        self.transport = transport
        let queue: Queue
        do { queue = try storage.loadQueue() } catch {
            // Better to go on without than never to open again. This only happens when the disk is damaged.
            queue = Queue(lastId: now(), problems: [Problem(id: 0, text: "Changes that were not sent yet couldn’t be read from this device, and are lost")])
        }
        self.queue = queue
        problems = queue.problems
        let stored = data == nil ? storage.loadState() : nil
        // The app may have closed before it could store what the last ones changed.
        let start = data.map { replay($0, queue.changes) } ?? stored.map { stored in replay(stored.data, queue.changes.filter { $0.id > stored.lastChange }) }
        let known = storage.load("origins").flatMap { try? JSONDecoder().decode([String: Origin].self, from: $0) } ?? [:]
        origins = known
        state = Overview(start ?? Snapshot(), today: localDate(), drafts: Set(known.filter(\.value.editing).keys))
        tag = queue.changes.isEmpty ? stored?.tag : nil
        connection.waiting = queue.changes.count
        if data != nil { saveSoon() }
    }

    private func show(_ data: Snapshot) { state = Overview(data, today: state.today, drafts: state.drafts) }

    /** Another day can start while the app is open. */
    public func updateToday() {
        let today = localDate()
        if state.today != today { state = Overview(state.data, today: today, drafts: state.drafts) }
    }

    public func tell(_ text: String, error: Bool = false, undo: (() -> Void)? = nil) { message = Message(text, error: error, undo: undo) }
    public func dismissMessage(_ which: Message) { if message === which { message = nil } }

    // Changing things.

    func change(_ method: String, _ path: String, _ body: Fields? = nil, name: String? = nil, _ apply: @escaping (Snapshot) -> Snapshot) {
        change([Step(method: method, path: path, body: body, name: name, apply: apply)])
    }

    /** Make changes, now and on the server once possible. */
    func change(_ steps: [Step]) {
        guard !steps.isEmpty, !removed else { return }
        let at = now()
        revision += 1
        tag = nil
        for step in steps { queue.changes.append(Change(id: queue.nextId(), method: step.method, path: step.path, body: step.body.map(JSON.object), name: step.name, at: at)) }
        store()
        show(steps.reduce(state.data) { $1.apply($0) })
        connection.waiting = queue.changes.count
        saveSoon()
        Job { await synchronize() }
    }

    /** Make a change, but only tell the server once it's too late to undo it. */
    func changeLater(_ step: Step, done: String, restore: @escaping (Snapshot) -> Snapshot) {
        change([step])
        let id = queue.lastId
        held.insert(id)
        defer {
            let told = message
            Job { [weak self] in
                try? await Job.sleep(for: .seconds(8))
                // With VoiceOver that can take longer.
                for _ in 0..<40 {
                    guard let self, let told, message === told else { break }
                    try? await Job.sleep(for: .seconds(1))
                }
                self?.release(id)
            }
        }
        tell(done) { [weak self] in
            guard let self else { return }
            guard held.remove(id) != nil else { return tell("It’s too late to undo that", error: true) }
            queue.changes.removeAll { $0.id == id }
            store()
            revision += 1
            show(restore(state.data))
            connection.waiting = queue.changes.count
            saveSoon()
            Job { await self.synchronize() }
        }
    }

    private func release(_ id: Int64) { if held.remove(id) != nil { Job { await synchronize() } } }
    /** Don't wait any longer with what can be undone. */
    public func releaseChanges() { held = [] }

    private func store() {
        if removed { return }
        let full = (try? storage.save(queue)) == nil
        if connection.full != full { connection.full = full }
    }

    // Storing the state takes a while when there is a lot, so it is done once for
    // changes that follow each other quickly. The changes themselves don't wait.

    @ObservationIgnored private var saving: Job<Void, Never>?
    @ObservationIgnored private var saveAgain = false
    private func saveSoon() {
        if saving != nil { return saveAgain = true }
        saving = Job {
            repeat {
                saveAgain = false
                try? await Job.sleep(for: .milliseconds(400))
                await write()
            } while saveAgain
            saving = nil
        }
    }

    private func write() async {
        guard state.user != nil, account.session != nil, !removed else { return }
        let stored = Stored(data: state.data, tag: tag, lastChange: queue.lastId), storage = storage
        // Without space it still works while it is open.
        await Job.detached { try? storage.save(stored) }.value
        // It may have been signed out meanwhile.
        if removed { storage.clear() } else if account.session == nil { storage.clearState() }
    }

    /** Wait until everything is stored. */
    public func settle() async {
        while let saving { await saving.value }
    }

    // Loading what isn't part of the state.

    /** Load something, or what it was last time. */
    public func load<T: Decodable & Sendable>(_ path: String, keep: Bool = true) async -> T? {
        do {
            let answer = try await api.send("GET", path, user: account.userId)
            let result: T = try Api.decode(answer.body)
            if keep, account.session != nil, !removed { try? storage.save(path, answer.body) }
            return result
        } catch let error as ApiError {
            if error.status == closedStatus { closed(error) } else if error.isUnreachable { disconnected(error) } else if error.status == 401 { synchronizeSoon() }
            // It's gone, or not there yet. The page that shows it says so, and asks again after every change.
            else if error.status == 404 { return nil } else { tell(error.message, error: true) }
        } catch {
            return nil
        }
        return remembered(path)
    }

    /** What something was the last time that it was loaded. */
    public func remembered<T: Decodable>(_ path: String) -> T? { storage.load(path).flatMap { try? JSONDecoder().decode(T.self, from: $0) } }

    /** Everything someone has access to, as JSON to keep. */
    public func export() async -> Data? {
        releaseChanges()
        await synchronize()
        do { return try await api.send("GET", "/export", user: account.userId).body } catch let error as ApiError {
            tell(error.isUnreachable ? "This isn’t possible while offline" : error.message, error: true)
        } catch { tell(error.localizedDescription, error: true) }
        return nil
    }

    /** The picture at the top of a project. */
    public func picture(_ projectId: String, _ image: String) async -> Data? {
        if let data = storage.load("image:\(image)") { return data }
        guard let data = try? await api.send("GET", "/projects/\(projectId)/images/\(image)").body else { return nil }
        keepPicture(image, data)
        return data
    }
    func keepPicture(_ image: String, _ data: Data) { if !removed { try? storage.save("image:\(image)", data) } }

    /** How many wait for an answer, which can bring a new session. The last one has ended by then. */
    private var asking = 0
    private var renewed = Date.distantPast

    /** The server doesn't know the session. */
    private func refusedSession() {
        // Or it was sent just before the new one was there.
        if asking > 0 || (0..<5).contains(Date().timeIntervalSince(renewed)) { retry() } else { signedOut() }
    }

    /**
     * Do something that needs a connection. Returns nothing after showing what went
     * wrong, or with `refused` when the server says no.
     */
    @discardableResult public func request(_ method: String, _ path: String, _ body: Fields? = nil, refused: ((String) -> Void)? = nil) async -> Fields? {
        // It may build on earlier changes.
        releaseChanges()
        await synchronize()
        // Something else can change in the meantime. That isn't a reason to refuse this.
        for _ in 1...3 where connection.waiting > 0 && connection.online && connection.stuck == nil { await synchronize() }
        let before = connection
        do {
            if before.stuck != nil { throw ApiError("Earlier changes have to be saved first, but the server can’t do that right now. Try again later", status: 500) }
            if before.waiting > 0 { throw ApiError("") }
            asking += 1
            defer { asking -= 1 }
            let answer = try await api.send(method, path, body.map(JSON.object), user: account.userId)
            // Such as after choosing another password, which ends all others.
            if let session = Api.sessionCookie(answer.cookies), !removed {
                account.session = session
                renewed = Date()
                onAccount(account)
            }
            await synchronize()
            return (try? JSONDecoder().decode(JSON.self, from: answer.body))?.fields ?? [:]
        } catch let error as ApiError {
            if error.isUnreachable {
                disconnected(error)
                // It may have arrived, with only the answer getting lost.
                let text = before.online && before.waiting == 0 ? "The connection was lost. Check whether this worked, as it may have." : "This isn’t possible while offline"
                if let refused { refused(text) } else { tell(text, error: true) }
            } else if let refused { refused(error.message) } else { tell(error.message, error: true) }
        } catch { tell("Something went wrong", error: true) }
        return nil
    }

    // Synchronizing.

    @ObservationIgnored private var running: Job<Void, Never>?
    @ObservationIgnored private var wanted = 0

    /** Send changes and load the latest state. Returns once everything until now is dealt with. */
    public func synchronize() async {
        wanted += 1
        let mine = wanted
        while true {
            if let running {
                let upTo = runningFor
                await running.value
                // That one started after this was asked.
                if upTo >= mine { return }
                continue
            }
            runningFor = wanted
            // On its own, as it has to go on when who asked for it isn't there anymore.
            let job = Job {
                await sendChanges()
                await loadState()
                running = nil
            }
            running = job
        }
    }
    @ObservationIgnored private var runningFor = 0

    @ObservationIgnored private var soon: Job<Void, Never>?
    public func synchronizeSoon() {
        soon?.cancel()
        soon = Job {
            try? await Job.sleep(for: .milliseconds(100))
            if !Job.isCancelled { await synchronize() }
        }
    }

    private func sendChanges() async {
        if connection.stuck != nil, connection.stuck?.id != next?.id { connection.stuck = nil }
        while let change = next, account.session != nil, !removed {
            guard await send(change) else { return }
            connection.waiting = queue.changes.count
        }
    }

    private func remove(_ change: Change) {
        queue.changes.removeAll { $0.id == change.id }
        store()
    }

    /** Send a change. Returns whether it is dealt with. */
    private func send(_ change: Change) async -> Bool {
        do {
            _ = try await api.send(change.method, change.path, change.body, user: account.userId, at: change.at)
            remove(change)
        } catch let error as ApiError {
            if await isTemporary(error, change) { return false }
            // Deleting or completing what is gone already is fine.
            if error.status == 404, change.method == "DELETE" || change.path.hasSuffix("/complete") { remove(change) }
            else {
                switch await rescue(change, error) {
                case nil: return false
                case false?: refuse(change, error.status == 404 ? "it no longer exists" : error.message)
                case true?: break
                }
            }
        } catch {
            return false
        }
        connection.stuck = nil
        connection.attempts = 0
        connected()
        return true
    }

    /** Whether to try again later. Never give up on a change when the server is to blame. */
    private func isTemporary(_ error: ApiError, _ change: Change) async -> Bool {
        // Something between us and the server can refuse or lose a single request, such
        // as a proxy with a limit. That shouldn't hold up everything after it forever.
        if error.isUnreachable {
            let reachable = await api.isReachable()
            if !reachable {
                disconnected(error)
                return true
            }
        }
        if error.status == 401 {
            refusedSession()
            return true
        }
        if error.status == closedStatus {
            closed(error)
            return true
        }
        if (1..<500).contains(error.status), error.status != 408, error.status != 429 { return false }
        connection.attempts = connection.stuck?.id == change.id ? connection.attempts + 1 : 1
        connection.stuck = change
        connection.online = true
        connection.blocked = false
        retry(after: min(60, 5 * pow(2, Double(min(connection.attempts - 1, 5)))))
        return true
    }

    /** Say that a change is not going to be saved, along with what was written. */
    private func refuse(_ change: Change, _ reason: String) {
        let body = change.body?.fields
        let written = ["content", "description"].compactMap { body?[$0]?.text }.filter { !$0.isEmpty }.joined(separator: "\n\n")
        giveUp(change, "Couldn’t save \(change.name.map { "“\(plainOf($0))”" } ?? "a change"): \(reason)", written.isEmpty ? nil : written)
    }

    /** Never only one of these, so that nothing is lost without telling. */
    private func giveUp(_ change: Change, _ text: String, _ content: String? = nil) {
        queue.changes.removeAll { $0.id == change.id }
        queue.problems.append(Problem(id: queue.nextId(), text: text, content: content))
        problems = queue.problems
        store()
    }

    public func dismiss(_ problem: Problem) {
        queue.problems.removeAll { $0.id == problem.id }
        problems = queue.problems
        store()
    }

    /** Give up on the change that the server fails to save, to get on with the rest. */
    public func skipStuck() async {
        guard let stuck = connection.stuck else { return }
        connection.stuck = nil
        // It may have been saved just now.
        if queue.changes.contains(where: { $0.id == stuck.id }) { refuse(stuck, "the server failed, so it was skipped") }
        connection.waiting = queue.changes.count
        await synchronize()
    }

    /** Keep a new task when the place or person it was meant for is gone. Returns nothing to try again later. */
    private func rescue(_ change: Change, _ error: ApiError) async -> Bool? {
        guard change.method == "POST", change.path == "/tasks", let body = change.body?.fields else { return false }
        func has(_ name: String) -> Bool { body[name].map { $0 != .null } ?? false }
        func without(_ names: String...) -> Fields { body.filter { !names.contains($0.key) } }
        let moved = error.status == 404 || ["section", "part of", "subtask"].contains { error.message.lowercased().contains($0) }
        let nested = has("section_id") || has("parent_id")
        let name = state.project(body["project_id"]?.text)?.name
        let place = "to \(name.map { "“\($0)”" } ?? "its project"), because its \(has("parent_id") ? "parent task" : "section") is gone"
        var attempts: [(Fields, String)] = []
        if moved, has("project_id"), nested { attempts.append((without("section_id", "parent_id"), place)) }
        if has("assignee_id") {
            attempts.append((without("assignee_id"), "without assigning it, because that person has no access to the project anymore"))
            if has("project_id"), nested { attempts.append((without("assignee_id", "section_id", "parent_id"), "\(place), and without assigning it")) }
        }
        if moved || has("assignee_id") { attempts.append((without("project_id", "section_id", "parent_id", "assignee_id"), "to your inbox, because its project is gone")) }
        for (input, how) in attempts {
            do {
                _ = try await api.send(change.method, change.path, .object(input), user: account.userId, at: change.at)
            } catch let error as ApiError {
                if await isTemporary(error, change) { return nil }
                continue
            } catch {
                return nil
            }
            giveUp(change, "“\(body["content"]?.text ?? "")” was added \(how)")
            return true
        }
        return false
    }

    private func loadState() async {
        // The server doesn't know about changes that wait.
        guard queue.changes.isEmpty, account.session != nil, !removed else { return }
        let started = revision
        do {
            let answer = try await api.send("GET", "/state", user: account.userId, known: tag)
            connected()
            if !answer.unchanged {
                var fresh = try await Job.detached { try Api.decode(answer.body) as Snapshot }.value
                guard started == revision, account.session != nil, !removed else { return }
                guard let user = fresh.user else { return signedOut() }
                fresh.comments = state.data.comments
                tag = answer.tag
                show(fresh)
                followOrigins(fresh)
                if user.name != account.name || user.email != account.email {
                    account.name = user.name
                    account.email = user.email
                    onAccount(account)
                }
                saveSoon()
            }
            connection.loaded = true
            connection.loads += 1
            await loadMissingComments()
        } catch let error as ApiError {
            if error.status == 401 { refusedSession() } else if error.isUnreachable { disconnected(error) } else if error.status == closedStatus { closed(error) } else { retry() }
        } catch {
            retry()
        }
    }

    /** Load the comments of a task, unless there are local changes. */
    public func loadComments(_ taskId: String) async {
        await replaceComments { api in
            let comments: [Comment] = try await api.get("/tasks/\(taskId)/comments")
            return { $0[taskId] = comments }
        }
    }

    /** Have all comments at hand, for when the connection goes away. */
    private func loadMissingComments() async {
        let missing = state.data.tasks.filter { $0.commentCount != state.comments(on: $0.id).count }
        if missing.count < 5 {
            for task in missing { await loadComments(task.id) }
        } else {
            await replaceComments { api in
                let all: [String: [Comment]] = try await api.get("/comments")
                return { $0 = all }
            }
        }
    }

    private func replaceComments(_ load: (Api) async throws -> (inout [String: [Comment]]) -> Void) async {
        guard queue.changes.isEmpty, account.session != nil else { return }
        let started = revision
        do {
            let apply = try await load(api)
            guard started == revision, account.session != nil, !removed else { return }
            var data = state.data
            apply(&data.comments)
            data.comments = data.comments.filter { state.task($0.key) != nil }
            guard data.comments != state.data.comments else { return }
            show(data)
            saveSoon()
        } catch {
            if let error = error as? ApiError, error.isUnreachable { disconnected(error) }
        }
    }

    // Connection.

    @ObservationIgnored private var retrying: (job: Job<Void, Never>, at: Date)?

    /** Check again in a while. */
    private func retry(after seconds: Double = 5) {
        let at = Date().addingTimeInterval(seconds)
        // Keep an earlier one, or something that fails often would postpone it forever.
        guard listening != nil, retrying.map({ $0.at > at }) ?? true else { return }
        retrying?.job.cancel()
        retrying = (Job {
            try? await Job.sleep(for: .seconds(seconds))
            guard !Job.isCancelled else { return }
            retrying = nil
            await synchronize()
        }, at)
    }

    private func disconnected(_ error: ApiError) {
        connection.online = false
        connection.blocked = error.blocked
        retry()
    }

    /** Changes stay here until the server opens again. */
    private func closed(_ error: ApiError) {
        connection.online = true
        connection.blocked = false
        connection.closed = error.message
        retry(after: 15)
    }

    private func connected() {
        connection.online = true
        connection.blocked = false
        connection.closed = nil
    }

    /** They signed in again, maybe while the last session still worked. */
    public func signedIn(_ account: Account, _ data: Snapshot) {
        guard !removed else { return }
        self.account = account
        revision += 1
        tag = nil
        connection.stuck = nil
        show(replay(data, queue.changes))
        saveSoon()
        synchronizeSoon()
    }

    /** A demo account that is gone by now, as nobody can sign in to it without another device. */
    @ObservationIgnored public private(set) var isOver = false

    private func signedOut() {
        guard !removed, account.session != nil else { return }
        isOver = state.user?.demoUntil != nil
        account.session = nil
        connection.loaded = false
        connection.stuck = nil
        revision += 1
        tag = nil
        storage.clearState()
        show(Snapshot())
        rest()
        onSignedOut()
    }

    @ObservationIgnored private var listening: Job<Void, Never>?

    /** Hear about changes from now on, for as long as the app is open. */
    public func listen() {
        updateToday()
        // The device may have slept in between, and then a lot can be missed.
        synchronizeSoon()
        guard listening == nil, account.session != nil else { return }
        listening = Job {
            async let days: Void = watchDays()
            async let events: Void = watchEvents()
            _ = await (days, events)
        }
    }

    private func watchDays() async {
        while !Job.isCancelled {
            // Not all at once, as the clock of the device can change.
            try? await Job.sleep(for: .seconds(min(60, max(1, nextMidnight().timeIntervalSinceNow))))
            if !Job.isCancelled { updateToday() }
        }
    }

    private func watchEvents() async {
        var failures = 0
        while !Job.isCancelled {
            #if !canImport(FoundationNetworking)
            // Losing the connection is a hint to check right away.
            try? await api.listen({
                failures = 0
                // Messages may have been missed.
                synchronizeSoon()
            }, { synchronizeSoon() })
            #endif
            if Job.isCancelled { return }
            // Also when it never opens, such as with a proxy that holds it back.
            synchronizeSoon()
            try? await Job.sleep(for: .seconds(min(60, 2 * pow(2, Double(failures)))))
            failures = min(5, failures + 1)
        }
    }

    public func rest() {
        listening?.cancel()
        listening = nil
        retrying?.job.cancel()
        retrying = nil
    }

    /** End the session, also on the server if it can be reached. Removes everything from the device. */
    public func signOut() async {
        let api = api
        removed = true
        rest()
        storage.clear()
        _ = try? await api.send("POST", "/auth/logout", quick: true)
    }
}
