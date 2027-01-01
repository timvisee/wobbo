// Counting completed tasks per day, week or month, see `web/src/lib/stats.ts` and `heatmap.ts`.

import Foundation

/** What the server tells. */
public struct Stats: Decodable, Sendable {
    public let total: Int
    public let recent: [Recent]
    public struct Recent: Decodable, Sendable {
        public let at: Int64
        public let projectId: String?
        enum CodingKeys: String, CodingKey { case at, projectId = "project_id" }
    }
}

public enum Period: String, CaseIterable, Sendable {
    case day, week, month
    public var title: String { ["30 days", "12 weeks", "12 months"][Period.allCases.firstIndex(of: self)!] }
    var count: Int { self == .day ? 30 : 12 }
}

public func startOfWeek(_ date: String, weekStart: Int) -> String { addDays(date, -((weekday(date) - weekStart + 7) % 7)) }

public func startOf(_ date: String, _ period: Period, weekStart: Int) -> String {
    switch period {
    case .day: date
    case .week: startOfWeek(date, weekStart: weekStart)
    case .month: monthStart(date)
    }
}

/** The start of the last periods, up to the one that has today in it. */
public func periods(today: String, _ period: Period, weekStart: Int) -> [String] {
    let last = startOf(today, period, weekStart: weekStart)
    return (1 - period.count...0).map { period == .month ? addMonths(last, $0) : addDays(last, period == .week ? $0 * 7 : $0) }
}

private func run(_ days: Set<String>, from start: String, _ step: Int) -> Int {
    var count = 0
    while days.contains(addDays(start, count * step)) { count += 1 }
    return count
}
/** Days in a row with something completed. Today doesn't break it yet. */
public func streak(_ days: Set<String>, today: String) -> Int { run(days, from: days.contains(today) ? today : addDays(today, -1), -1) }
public func longestStreak(_ days: Set<String>) -> Int { days.filter { !days.contains(addDays($0, -1)) }.map { run(days, from: $0, 1) }.max() ?? 0 }

/** The day of the week with the most. Nothing while that says little. */
public func busiestWeekday(_ counts: [String: Int]) -> String? {
    var sums = Array(repeating: 0, count: 7)
    for (day, count) in counts { sums[weekday(day)] += count }
    let most = sums.max()!, all = sums.reduce(0, +)
    // It has to stand out from an even spread.
    if all < 30 || Double(most) < Double(all) / 7 * 1.2 || sums.count(where: { $0 == most }) > 1 { return nil }
    return dayNames[sums.firstIndex(of: most)!]
}

/** From which count each level starts. One very busy day doesn't make all others look empty. */
public func thresholds(_ counts: [Int]) -> [Int] {
    let busy = counts.filter { $0 > 0 }.sorted()
    guard !busy.isEmpty else { return [1, 2, 3, 4] }
    return [0.25, 0.5, 0.75].reduce(into: [1]) { steps, part in steps.append(max(busy[min(busy.count - 1, Int(Double(busy.count) * part))], steps.last! + 1)) }
}
public func levelOf(_ count: Int, _ steps: [Int]) -> Int { steps.count { count >= $0 } }

/** Without days that are still to come. */
public struct Week: Equatable, Sendable {
    public let days: [String]
    /** For the first week that starts in it, or empty. */
    public let month: String
}

/** The last weeks, up to today. */
public func weeksUntil(_ today: String, weekStart: Int, count: Int = 53) -> [Week] {
    let first = addDays(startOfWeek(today, weekStart: weekStart), -7 * (count - 1))
    var last = ""
    return (0..<count).map { i in
        let days = (0..<7).map { addDays(first, i * 7 + $0) }.filter { $0 <= today }, month = days[0].prefix(7)
        let isNew = month != last
        last = String(month)
        // One at the very start may be cut off by the next.
        let fits = i > 0 || addDays(days[0], 14).prefix(7) == month
        return Week(days: days, month: isNew && fits ? shortMonth(days[0]) : "")
    }
}

/** Such as Jan. */
public func shortMonth(_ date: String) -> String { Day(date).map { String(monthNames[$0.month - 1].prefix(3)) } ?? "" }
/** Such as 5 Jan. */
public func shortDate(_ date: String) -> String { "\(dayOf(date)) \(shortMonth(date))" }
