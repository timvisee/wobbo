// What the server sends, see `web/src/lib/types.ts`.
// Dates are `YYYY-MM-DD` and times are `HH:MM`, both in local time.

import Foundation

/** Nested tasks, including the one at the top. */
public let maxLevels = 6

/** Everything that the user can see, which is kept on the device. */
public struct Snapshot: Codable, Sendable {
    public var user: User?
    public var projects: [Project]
    public var sections: [ProjectSection]
    /** By project. */
    public var members: [String: [Member]]
    public var tasks: [Task]
    /** Only those with settings, tasks can name others. */
    public var labels: [TaskLabel]
    public var templates: [Template]
    public var server: Server
    /** The task or project of each unread notification. */
    public var unread: [String]
    /** Completed tasks that open ones have a link to. */
    public var mentioned: [Mentioned]
    /** Open tasks that others wait for, which this user can't see. */
    public var waitsElsewhere: [String]
    /** Projects of this user that are also here as one of someone else. */
    public var doubles: [SameProject]
    /** By task. The server sends these apart. */
    public var comments: [String: [Comment]]

    enum CodingKeys: String, CodingKey { case user, projects, sections, members, tasks, labels, templates, server, unread, mentioned, comments, doubles, waitsElsewhere = "waits_elsewhere" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        user = try fields.decodeIfPresent(User.self, forKey: .user)
        projects = try fields.value(.projects, or: [])
        sections = try fields.value(.sections, or: [])
        members = try fields.value(.members, or: [:])
        tasks = try fields.value(.tasks, or: [])
        labels = try fields.value(.labels, or: [])
        templates = try fields.value(.templates, or: [])
        server = try fields.value(.server, or: Server())
        unread = try fields.value(.unread, or: [])
        mentioned = try fields.value(.mentioned, or: [])
        waitsElsewhere = try fields.value(.waitsElsewhere, or: [])
        doubles = try fields.value(.doubles, or: [])
        comments = try fields.value(.comments, or: [:])
    }

    public init(
        user: User? = nil, projects: [Project] = [], sections: [ProjectSection] = [], members: [String: [Member]] = [:], tasks: [Task] = [], labels: [TaskLabel] = [],
        comments: [String: [Comment]] = [:]
    ) {
        self.user = user
        self.projects = projects
        self.sections = sections
        self.members = members
        self.tasks = tasks
        self.labels = labels
        self.comments = comments
        templates = []
        server = Server()
        doubles = []
        unread = []
        mentioned = []
        waitsElsewhere = []
    }
}

public struct Mentioned: Codable, Sendable, Equatable { public let id: String, content: String }

public struct User: Codable, Sendable, Equatable {
    public let id: String
    public var name: String
    public var email: String
    public var isAdmin: Bool
    public var createdAt: Int64
    public var hasPassword: Bool
    /** Whether the account is connected to single sign-on. */
    public var hasSso: Bool
    public var hasCalendar: Bool
    /** Whether signing in with a password takes a code too. */
    public var twoStep: Bool
    /** When a demo account is deleted. Nothing for others. */
    public var demoUntil: Int64?
    /** Only what was chosen, see `Settings`. */
    public var settings: Fields

    enum CodingKeys: String, CodingKey { case id, name, email, settings, demoUntil = "demo_until", isAdmin = "is_admin", createdAt = "created_at", hasPassword = "has_password", hasSso = "has_sso", hasCalendar = "has_calendar", twoStep = "two_step" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        name = try fields.value(.name, or: "")
        email = try fields.value(.email, or: "")
        hasPassword = try fields.value(.hasPassword, or: true)
        hasSso = try fields.value(.hasSso, or: false)
        hasCalendar = try fields.value(.hasCalendar, or: false)
        twoStep = try fields.value(.twoStep, or: false)
        isAdmin = try fields.value(.isAdmin, or: false)
        createdAt = try fields.value(.createdAt, or: 0)
        demoUntil = try fields.decodeIfPresent(Int64.self, forKey: .demoUntil)
        settings = try fields.value(.settings, or: [:])
    }

    public init(id: String, name: String = "", email: String = "", settings: Fields = [:]) {
        self.id = id
        self.name = name
        self.email = email
        self.settings = settings
        isAdmin = false
        createdAt = 0
        hasPassword = true
        (hasSso, hasCalendar, twoStep) = (false, false, false)
    }
}

public struct Member: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var name: String
    public var email: String
    public var disabled: Bool

    enum CodingKeys: String, CodingKey { case id, name, email, disabled }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        name = try fields.value(.name, or: "")
        email = try fields.value(.email, or: "")
        disabled = try fields.value(.disabled, or: false)
    }

    public init(id: String, name: String, email: String = "", disabled: Bool = false) {
        self.id = id
        self.name = name
        self.email = email
        self.disabled = disabled
    }
}

public struct Project: Changeable, Sendable, Equatable, Identifiable {
    public let id: String
    public var ownerId: String
    public var name: String
    public var color: String
    public var isInbox: Bool
    public var archived: Bool
    public var position: Double
    public var favorite: Bool
    /** `list` or `board`. */
    public var layout: String
    public var isBoard: Bool { layout == "board" }
    /** What was changed about how it shows its tasks. */
    public var view: Fields?
    public var look: Look?
    /** Whether everyone in it can change the name, color and look. */
    public var membersEdit = false
    /** What only this user calls it. That is in `name` then, and what others see in `sharedName`. */
    public var ownName, ownColor, sharedName, sharedColor: String?
    /** Whether `look` is only for this user. What others see is in `sharedLook` then. */
    public var ownLook = false
    public var sharedLook: Look?
    /** Set while it is only there to change a template. */
    public var editing: Editing?
    public var lookForAll: Look? { ownLook ? sharedLook : look }
    public var nameForAll: String { sharedName ?? name }
    public var colorForAll: String { sharedColor ?? color }

    /** With a look of their own, or that of everyone. */
    func withOwnLook(_ look: Look?) -> Project { changedLook(look, isOwn: true, shared: lookForAll) }
    func withoutOwnLook() -> Project { changedLook(lookForAll, isOwn: false, shared: nil) }
    func withSharedLook(_ look: Look?) -> Project { changedLook(look, isOwn: false, shared: nil) }
    private func changedLook(_ look: Look?, isOwn: Bool, shared: Look?) -> Project {
        var next = self
        (next.look, next.ownLook, next.sharedLook) = (look, isOwn, shared)
        return next
    }

    /** What someone calls it goes before what it's called for everyone. */
    func changed(_ input: Fields) -> Project {
        let name = input["name"]?.text ?? nameForAll, color = input["color"]?.text ?? colorForAll
        var next = with(input.filter { $0.key != "name" && $0.key != "color" })
        (next.name, next.color) = (next.ownName ?? name, next.ownColor ?? color)
        (next.sharedName, next.sharedColor) = (next.ownName == nil ? nil : name, next.ownColor == nil ? nil : color)
        return next
    }

    enum CodingKeys: String, CodingKey {
        case id, name, color, archived, position, favorite, layout, view, look, editing, ownerId = "owner_id", isInbox = "is_inbox"
        case membersEdit = "members_edit", ownName = "own_name", ownColor = "own_color", sharedName = "shared_name", sharedColor = "shared_color", ownLook = "own_look", sharedLook = "shared_look"
    }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        ownerId = try fields.value(.ownerId, or: "")
        name = try fields.value(.name, or: "")
        color = try fields.value(.color, or: "gray")
        isInbox = try fields.value(.isInbox, or: false)
        archived = try fields.value(.archived, or: false)
        position = try fields.value(.position, or: 0)
        favorite = try fields.value(.favorite, or: false)
        layout = try fields.value(.layout, or: "list")
        view = try fields.decodeIfPresent(Fields.self, forKey: .view)
        look = try fields.decodeIfPresent(Look.self, forKey: .look)
        membersEdit = try fields.value(.membersEdit, or: false)
        ownName = try fields.decodeIfPresent(String.self, forKey: .ownName)
        ownColor = try fields.decodeIfPresent(String.self, forKey: .ownColor)
        sharedName = try fields.decodeIfPresent(String.self, forKey: .sharedName)
        sharedColor = try fields.decodeIfPresent(String.self, forKey: .sharedColor)
        ownLook = try fields.value(.ownLook, or: false)
        sharedLook = try fields.decodeIfPresent(Look.self, forKey: .sharedLook)
        editing = try fields.decodeIfPresent(Editing.self, forKey: .editing)
    }

    public init(id: String, name: String, ownerId: String = "", color: String = "gray", isInbox: Bool = false, archived: Bool = false, position: Double = 0, layout: String = "list", view: Fields? = nil) {
        self.id = id
        self.name = name
        self.ownerId = ownerId
        self.color = color
        self.isInbox = isInbox
        self.archived = archived
        self.position = position
        self.layout = layout
        self.view = view
        favorite = false
        look = nil
    }
}

public struct ProjectSection: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var projectId: String
    public var name: String
    public var position: Double
    /** Put away together with what is in it. */
    public var archived: Bool

    enum CodingKeys: String, CodingKey { case id, name, position, archived, projectId = "project_id" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        projectId = try fields.decode(String.self, forKey: .projectId)
        name = try fields.value(.name, or: "")
        position = try fields.value(.position, or: 0)
        archived = try fields.value(.archived, or: false)
    }

    public init(id: String, projectId: String, name: String, position: Double = 0, archived: Bool = false) {
        self.id = id
        self.projectId = projectId
        self.name = name
        self.position = position
        self.archived = archived
    }
}

public struct TaskLabel: Codable, Sendable, Equatable {
    public var name: String
    public var color: String
    public var favorite: Bool

    enum CodingKeys: String, CodingKey { case name, color, favorite }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        name = try fields.decode(String.self, forKey: .name)
        color = try fields.value(.color, or: "gray")
        favorite = try fields.value(.favorite, or: false)
    }
    init(name: String, color: String, favorite: Bool) { (self.name, self.color, self.favorite) = (name, color, favorite) }
}

public struct Comment: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var userId: String?
    public var userName: String?
    public var content: String
    public var createdAt: Int64

    enum CodingKeys: String, CodingKey { case id, content, userId = "user_id", userName = "user_name", createdAt = "created_at" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        userId = try fields.decodeIfPresent(String.self, forKey: .userId)
        userName = try fields.decodeIfPresent(String.self, forKey: .userName)
        content = try fields.value(.content, or: "")
        createdAt = try fields.value(.createdAt, or: 0)
    }

    init(id: String, userId: String?, userName: String?, content: String, createdAt: Int64) {
        self.id = id
        self.userId = userId
        self.userName = userName
        self.content = content
        self.createdAt = createdAt
    }
}

/** What administrators chose for everyone. */
public struct Server: Codable, Sendable, Equatable {
    public var name: String
    public var version: String?
    public var accent: String
    public var announcement: String
    public var keepDeletedDays: Int
    /** Whether it can send email. */
    public var mail: Bool
    public var guestLinks: Bool
    /** Whether people can keep another account in sync. */
    public var accountSync: Bool
    /** What is wrong with it, for administrators. */
    public var problems: [Trouble]
    public struct Trouble: Codable, Sendable, Equatable {
        public let name: String
        public let title: String
        public let since: Int64?
    }

    enum CodingKeys: String, CodingKey { case name, version, accent, announcement, mail, problems, keepDeletedDays = "keep_deleted_days", guestLinks = "guest_links", accountSync = "account_sync" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        name = try fields.value(.name, or: "Wobbo")
        version = try fields.decodeIfPresent(String.self, forKey: .version)
        accent = try fields.value(.accent, or: "green")
        announcement = try fields.value(.announcement, or: "")
        keepDeletedDays = try fields.value(.keepDeletedDays, or: 30)
        mail = try fields.value(.mail, or: false)
        guestLinks = try fields.value(.guestLinks, or: true)
        accountSync = try fields.value(.accountSync, or: false)
        problems = try fields.value(.problems, or: [])
    }

    init() {
        name = "Wobbo"
        accent = "green"
        announcement = ""
        keepDeletedDays = 30
        mail = false
        guestLinks = true
        accountSync = false
        problems = []
    }
}

public struct Schedule: Codable, Sendable, Equatable {
    public var dueDate: String?
    public var dueTime: String?
    public var recurrence: String?

    public init(dueDate: String? = nil, dueTime: String? = nil, recurrence: String? = nil) {
        self.dueDate = dueDate
        self.dueTime = dueTime
        self.recurrence = recurrence
    }

    public var fields: Fields { ["due_date": JSON(dueDate), "due_time": JSON(dueTime), "recurrence": JSON(recurrence)] }
}

public struct Task: Changeable, Sendable, Equatable, Identifiable {
    public let id: String
    public var projectId: String
    public var sectionId: String?
    public var parentId: String?
    public var content: String
    public var description: String
    /** From 1, most urgent, to 4. */
    public var priority: Int
    public var dueDate: String?
    public var dueTime: String?
    public var recurrence: String?
    public var assigneeId: String?
    public var createdBy: String?
    public var position: Double
    /** In milliseconds, like all moments. */
    public var completedAt: Int64?
    public var createdAt: Int64
    /** Left out of lists before this day. */
    public var waitUntil: String?
    /** Left out of lists until this task in the same project is done. */
    public var waitsFor: String?
    public var labels: [String]
    public var commentCount: Int
    /** Who take turns when it repeats, in order. */
    public var turns: [String]
    public var lastDoneAt: Int64?
    public var guestName: String?

    public var isDone: Bool { completedAt != nil }
    /** Whether it repeats around a day, instead of on it. */
    public var isFlexible: Bool { recurrence?.split(separator: ";").contains("FLEX=1") ?? false }
    public var schedule: Schedule { Schedule(dueDate: dueDate, dueTime: dueTime, recurrence: recurrence) }

    enum CodingKeys: String, CodingKey {
        case id, content, description, priority, recurrence, position, labels, turns
        case projectId = "project_id", sectionId = "section_id", parentId = "parent_id", dueDate = "due_date", dueTime = "due_time", assigneeId = "assignee_id"
        case createdBy = "created_by", completedAt = "completed_at", createdAt = "created_at", waitUntil = "wait_until", waitsFor = "waits_for"
        case commentCount = "comment_count", lastDoneAt = "last_done_at", guestName = "guest_name"
    }

    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        projectId = try fields.decode(String.self, forKey: .projectId)
        sectionId = try fields.decodeIfPresent(String.self, forKey: .sectionId)
        parentId = try fields.decodeIfPresent(String.self, forKey: .parentId)
        content = try fields.value(.content, or: "")
        description = try fields.value(.description, or: "")
        priority = try fields.value(.priority, or: 4)
        dueDate = try fields.decodeIfPresent(String.self, forKey: .dueDate)
        dueTime = try fields.decodeIfPresent(String.self, forKey: .dueTime)
        recurrence = try fields.decodeIfPresent(String.self, forKey: .recurrence)
        assigneeId = try fields.decodeIfPresent(String.self, forKey: .assigneeId)
        createdBy = try fields.decodeIfPresent(String.self, forKey: .createdBy)
        position = try fields.value(.position, or: 0)
        completedAt = try fields.decodeIfPresent(Int64.self, forKey: .completedAt)
        createdAt = try fields.value(.createdAt, or: 0)
        waitUntil = try fields.decodeIfPresent(String.self, forKey: .waitUntil)
        waitsFor = try fields.decodeIfPresent(String.self, forKey: .waitsFor)
        labels = try fields.value(.labels, or: [])
        commentCount = try fields.value(.commentCount, or: 0)
        turns = try fields.value(.turns, or: [])
        lastDoneAt = try fields.decodeIfPresent(Int64.self, forKey: .lastDoneAt)
        guestName = try fields.decodeIfPresent(String.self, forKey: .guestName)
    }

    public init(
        id: String, projectId: String = "inbox", sectionId: String? = nil, parentId: String? = nil, content: String = "", priority: Int = 4, dueDate: String? = nil,
        dueTime: String? = nil, recurrence: String? = nil, assigneeId: String? = nil, createdBy: String? = nil, position: Double = 0, completedAt: Int64? = nil,
        createdAt: Int64 = 0, waitUntil: String? = nil, waitsFor: String? = nil, labels: [String] = [], turns: [String] = []
    ) {
        self.id = id
        self.projectId = projectId
        self.sectionId = sectionId
        self.parentId = parentId
        self.content = content
        description = ""
        self.priority = priority
        self.dueDate = dueDate
        self.dueTime = dueTime
        self.recurrence = recurrence
        self.assigneeId = assigneeId
        self.createdBy = createdBy
        self.position = position
        self.completedAt = completedAt
        self.createdAt = createdAt
        self.waitUntil = waitUntil
        self.waitsFor = waitsFor
        self.labels = labels
        commentCount = 0
        self.turns = turns
    }
}

/** What a server says about itself before signing in. */
public struct AuthInfo: Decodable, Sendable {
    public let name: String
    public let needsSetup: Bool
    /** Whether apps can sign in. Older servers don't say. */
    public let app: Bool
    public let passwordLogin: Bool
    /** The name of the provider for single sign-on. */
    public let sso: String?

    enum CodingKeys: String, CodingKey { case name, app, sso, needsSetup = "needs_setup", passwordLogin = "password_login" }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        name = try fields.value(.name, or: "Wobbo")
        needsSetup = try fields.value(.needsSetup, or: false)
        app = try fields.value(.app, or: false)
        passwordLogin = try fields.value(.passwordLogin, or: true)
        sso = try fields.decodeIfPresent(String.self, forKey: .sso)
    }
}
