// Predicts the next occurrence of a recurring task, to show it right away. Has to
// match src/recurrence.rs, which is tested with the same cases.

import Foundation

/** Dates are compared as text, so there is none after the year 9999. */
public func nextOccurrence(rule: String, due: String, today: String) -> String? {
    guard let due = Day(due), let today = Day(today), let next = findNext(rule, due, today), next.year <= 9999 else { return nil }
    if let end = endOf(rule), next.text > end { return nil }
    return next.text
}

func ruleParts(_ rule: String) -> [String: String] {
    var parts: [String: String] = [:]
    for part in rule.split(separator: ";") {
        let pair = part.split(separator: "=", maxSplits: 1)
        if pair.count == 2 { parts[String(pair[0])] = String(pair[1]) }
    }
    return parts
}

/** The last day that it can be due. */
public func endOf(_ rule: String) -> String? {
    guard let until = ruleParts(rule)["UNTIL"], until.count >= 8, until.prefix(8).allSatisfy(\.isNumber) else { return nil }
    return "\(until.prefix(4))-\(until.dropFirst(4).prefix(2))-\(until.dropFirst(6).prefix(2))"
}

public func withEnd(_ rule: String, _ end: String?) -> String {
    let rest = rule.split(separator: ";").filter { !$0.hasPrefix("UNTIL=") }.joined(separator: ";")
    return end.map { "\(rest);UNTIL=\($0.replacingOccurrences(of: "-", with: ""))" } ?? rest
}

/** Turn a rule into one that is flexible, or not when that makes no sense. */
public func flexibleRule(_ rule: String) -> String? {
    let parts = rule.split(separator: ";").map(String.init)
    if parts.contains(where: { $0.hasPrefix("BYDAY=") && $0.contains(",") }) { return nil }
    return (parts.filter { $0.hasPrefix("FREQ=") || $0.hasPrefix("INTERVAL=") } + ["FLEX=1"] + parts.filter { $0.hasPrefix("UNTIL=") }).joined(separator: ";")
}

public func strictRule(_ rule: String) -> String { rule.replacingOccurrences(of: ";FLEX=1", with: "") }

/** What is usual for a day. */
public func usualRules(_ date: String) -> [String] {
    let day = dayOf(date), code = dayCodes[weekday(date)], nth = day + 7 > daysInMonth(date) ? -1 : (day + 6) / 7
    return [
        "FREQ=DAILY", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", "FREQ=WEEKLY;BYDAY=\(code)", "FREQ=WEEKLY;INTERVAL=2", "FREQ=MONTHLY;BYMONTHDAY=\(day)", "FREQ=MONTHLY;BYDAY=\(nth)\(code)", "FREQ=YEARLY",
    ]
}

/** Days that are chosen often. Those that are the same only once. */
public struct QuickDay: Identifiable, Sendable {
    public let name, icon, date: String
    public var id: String { date }

    /** The next Saturday. */
    static func weekend(_ today: String) -> String { addDays(today, 7 - (weekday(today) + 2) % 7) }
    static func nextWeek(_ today: String) -> String { addDays(today, 7 - weekday(today)) }
    private static func once(_ days: [QuickDay]) -> [QuickDay] { days.enumerated().filter { i, each in !days.prefix(i).contains { $0.date == each.date } }.map(\.element) }

    /** When to do something. */
    public static func due(_ today: String) -> [QuickDay] {
        once([
            QuickDay(name: "Today", icon: "star", date: today), QuickDay(name: "Tomorrow", icon: "sunrise", date: addDays(today, 1)), QuickDay(name: "Weekend", icon: "sofa", date: weekend(today)),
            QuickDay(name: "Next week", icon: "calendar.badge.clock", date: nextWeek(today)),
        ].sorted { $0.date < $1.date })
    }
    /** Until when to hide something. */
    public static func wait(_ today: String) -> [QuickDay] {
        once([
            QuickDay(name: "Tomorrow", icon: "sunrise", date: addDays(today, 1)), QuickDay(name: "Weekend", icon: "sofa", date: weekend(today)), QuickDay(name: "Next week", icon: "calendar.badge.clock", date: nextWeek(today)),
            QuickDay(name: "Next month", icon: "calendar", date: addMonths(monthStart(today), 1)),
        ].sorted { $0.date < $1.date })
    }
}

/**
 * The rule to go on with. It remembers the day when the next month is too short
 * for it, as it would stay on that earlier day otherwise.
 */
func ruleAfter(_ rule: String, due: String, next: String) -> String {
    let parts = ruleParts(rule)
    let fixed = ["MONTHLY", "YEARLY"].contains(parts["FREQ"]) && parts["BYMONTHDAY"] == nil && parts["BYDAY"] == nil && parts["FROM"] != "DONE" && parts["FLEX"] == nil
    guard fixed, let from = Day(due), let to = Day(next), to.day < from.day else { return rule }
    return "\(rule);BYMONTHDAY=\(from.day)"
}

/** Such as the second Monday in a month, or the last with -1. */
func nthWeekday(_ month: Day, _ nth: Int, _ weekday: Int) -> Day {
    let first = Day(month.year, month.month, 1)
    let start = first.adding(days: (weekday - first.weekday + 7) % 7)
    return start.adding(days: nth > 0 ? (nth - 1) * 7 : (first.monthLength - start.day) / 7 * 7)
}

private func findNext(_ rule: String, _ due: Day, _ today: Day) -> Day? {
    let parts = ruleParts(rule)
    let freq = parts["FREQ"]
    let interval = max(1, parts["INTERVAL"].flatMap { Int($0) } ?? 1)
    if parts["FLEX"] != nil {
        let next = switch freq {
        case "MONTHLY": today.adding(months: interval)
        case "YEARLY": today.adding(months: interval * 12)
        case "WEEKLY": today.adding(days: interval * 7)
        default: today.adding(days: interval)
        }
        // Never the same day, which would look like the same occurrence.
        return next == due ? next.adding(days: 1) : next
    }
    let base = parts["FROM"] == "DONE" ? today : due
    let after = max(due, today)
    let behind = max(0, after.number - base.number)
    func every(_ days: Int) -> Day { base.adding(days: (behind / days + 1) * days) }
    if freq == "DAILY" { return every(interval) }
    let byDay = parts["BYDAY"]
    if freq == "WEEKLY" {
        guard let byDay else { return every(interval * 7) }
        let days = byDay.split(separator: ",").compactMap { dayCodes.firstIndex(of: String($0)) }
        let monday = base.adding(days: -base.weekday)
        for n in 1...(interval + 1) * 7 {
            let date = after.adding(days: n)
            if days.contains(date.weekday) && (date.number - monday.number) / 7 % interval == 0 { return date }
        }
        return nil
    }

    let step = interval * (freq == "YEARLY" ? 12 : 1)
    let day = parts["BYMONTHDAY"].flatMap { Int($0) } ?? base.day
    var month = Day(base.year, base.month, 1)
    while month.year <= 9999 {
        let date: Day
        if let byDay {
            guard let nth = Int(byDay.dropLast(2)), let weekday = dayCodes.firstIndex(of: String(byDay.suffix(2))) else { return nil }
            date = nthWeekday(month, nth, weekday)
        } else {
            date = Day(month.year, month.month, day == -1 ? month.monthLength : min(day, month.monthLength))
        }
        if date > after { return date }
        month = month.adding(months: step)
    }
    return nil
}
