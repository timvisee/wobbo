// Preferences that are part of the account, see `web/src/lib/settings.svelte.ts`.

import Foundation

public struct Settings: Sendable {
    let fields: Fields

    public var accent: String? { fields["accent"]?.text }
    /** 0 for Monday up to 6 for Sunday. */
    public var weekStart: Int { fields["week_start"]?.number ?? 0 }
    public var timeFormat: String { fields["time_format"]?.text ?? "auto" }
    /** What opens first. */
    public var home: String { fields["home"]?.text ?? "today" }
    /** Where completed tasks of a project are shown: in their `section` or `below` everything. */
    public var completedIn: String { fields["completed_in"]?.text ?? "section" }
    /** Which subtasks are shown until someone folds or unfolds them: in `projects`, always `shown`, or `folded`. */
    public var subtasks: String { fields["subtasks"]?.text ?? "projects" }
    public var foldSections: Bool { fields["fold_sections"]?.flag ?? false }
    /** Whether someone is done with the first steps. */
    public var started: Bool { fields["started"]?.flag ?? false }
    public var goal: Int { fields["goal"]?.number ?? 5 }
    public var timezone: String? { fields["timezone"]?.text }
    /** What someone chose for the app. */
    public var look: Appearance { Appearance(fields["look"]?.fields ?? [:]) }
    /** Whether to show how others made their projects look. */
    public var looks: Bool { fields["looks"]?.flag ?? true }
    public var notifyDue: Bool { fields["notify_due"]?.flag ?? true }
    /** In minutes. */
    public var notifyBefore: Int { fields["notify_before"]?.number ?? 0 }
    public var notifyOverview: Bool { fields["notify_overview"]?.flag ?? false }
    public var notifyOverviewAt: String { fields["notify_overview_at"]?.text ?? "08:00" }
    public var notifyAssigned: Bool { fields["notify_assigned"]?.flag ?? false }
    public var notifyComments: Bool { fields["notify_comments"]?.flag ?? false }
    /** The order that someone chose for a day. */
    public func planned(on day: String) -> [String]? {
        guard let plan = fields["planned"]?.fields, plan["date"]?.text == day else { return nil }
        return plan["ids"]?.items?.compactMap(\.text)
    }
    /** Whether to bring up planning. */
    public var planHint: Bool { fields["plan_hint"]?.flag ?? true }
    /** The day that planning was put off. */
    var planLater: String? { fields["plan_later"]?.text }
    func view(_ page: Page) -> Fields? { fields["views"]?.fields?[page.rawValue]?.fields }
    var views: Fields { fields["views"]?.fields ?? [:] }
    /** Features that people can do without. */
    public func uses(_ feature: Feature) -> Bool { fields["feature_\(feature.rawValue)"]?.flag ?? true }
}

public enum Feature: String, CaseIterable, Sendable {
    case plan, templates, chores, waiting, statistics
    public var title: String { self == .plan ? "Plan my day" : self == .waiting ? "Waiting tasks" : rawValue.capitalized }
    public var about: String {
        switch self {
        case .plan: "Go through your tasks and pick what to do today"
        case .templates: "Save projects and tasks to use them again, such as a packing list"
        case .chores: "Take turns with others, and repeat roughly every so often"
        case .waiting: "Hide a task until a day, or until another task is done"
        case .statistics: "See how much you complete, with a daily goal"
        }
    }
}

public let priorityNames = ["", "Urgent", "High", "Medium", "None"]

/** For projects and labels, as RGB. */
public let projectColors: [(name: String, value: UInt32)] = [
    ("gray", 0x8a9099), ("red", 0xd5484a), ("orange", 0xe07b2e), ("yellow", 0xd3a11b), ("green", 0x4f9d4a),
    ("teal", 0x26968a), ("blue", 0x3f83d6), ("purple", 0x8a63cf), ("pink", 0xcf5a9b), ("brown", 0x96694c),
]
public func projectColor(_ name: String) -> UInt32 { (projectColors.first { $0.name == name } ?? projectColors[0]).value }
