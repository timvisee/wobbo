// Dates are handled as `YYYY-MM-DD` text, see `web/src/lib/dates.ts`. The calendar is always the
// Gregorian one, also on devices that are set to another.

import Foundation

let dayCodes = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
public let dayNames = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
let monthNames = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]

/** A day, to calculate with. */
struct Day: Equatable, Comparable {
    /** Since 1970. */
    let number: Int
    let year: Int, month: Int, day: Int

    init(number: Int) {
        // See https://howardhinnant.github.io/date_algorithms.html, in which years start in March.
        let shifted = number + 719_468
        let era = (shifted >= 0 ? shifted : shifted - 146_096) / 146_097
        let ofEra = shifted - era * 146_097
        let yearOfEra = (ofEra - ofEra / 1460 + ofEra / 36_524 - ofEra / 146_096) / 365
        let ofYear = ofEra - (365 * yearOfEra + yearOfEra / 4 - yearOfEra / 100)
        let part = (5 * ofYear + 2) / 153
        self.number = number
        day = ofYear - (153 * part + 2) / 5 + 1
        month = part < 10 ? part + 3 : part - 9
        year = yearOfEra + era * 400 + (month <= 2 ? 1 : 0)
    }

    init(_ year: Int, _ month: Int, _ day: Int) {
        let shifted = month <= 2 ? year - 1 : year
        let era = (shifted >= 0 ? shifted : shifted - 399) / 400
        let ofEra = shifted - era * 400
        let ofYear = (153 * (month > 2 ? month - 3 : month + 9) + 2) / 5 + day - 1
        number = era * 146_097 + ofEra * 365 + ofEra / 4 - ofEra / 100 + ofYear - 719_468
        self.year = year
        self.month = month
        self.day = day
    }

    /** Nothing if there is no such day. */
    init?(_ text: String) {
        let parts = text.split(separator: "-").map { Int($0) }
        guard parts.count == 3, let year = parts[0], let month = parts[1], let day = parts[2], (1...12).contains(month), day >= 1, day <= Day.length(year, month) else { return nil }
        self.init(year, month, day)
    }

    static func length(_ year: Int, _ month: Int) -> Int {
        if month == 2 { return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) ? 29 : 28 }
        return [4, 6, 9, 11].contains(month) ? 30 : 31
    }

    var monthLength: Int { Day.length(year, month) }
    /** 0 for Monday up to 6 for Sunday. */
    var weekday: Int { ((number + 3) % 7 + 7) % 7 }
    var text: String { String(format: "%04d-%02d-%02d", year, month, day) }

    func adding(days: Int) -> Day { Day(number: number + days) }

    /** Clamped to the end of shorter months. */
    func adding(months: Int) -> Day {
        let total = year * 12 + month - 1 + months
        return Day(total / 12, total % 12 + 1, min(day, Day.length(total / 12, total % 12 + 1)))
    }

    static func < (a: Day, b: Day) -> Bool { a.number < b.number }
}

func gregorian(_ zone: TimeZone) -> Calendar {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = zone
    return calendar
}

public func localDate(_ at: Date = Date(), zone: TimeZone = .current) -> String {
    let parts = gregorian(zone).dateComponents([.year, .month, .day], from: at)
    return Day(parts.year!, parts.month!, parts.day!).text
}

/** When the next day starts. */
public func nextMidnight(after at: Date = Date(), zone: TimeZone = .current) -> Date {
    let calendar = gregorian(zone)
    return calendar.startOfDay(for: calendar.date(byAdding: .day, value: 1, to: at)!)
}

func addDays(_ date: String, _ days: Int) -> String { Day(date)?.adding(days: days).text ?? date }
func daysBetween(_ a: String, _ b: String) -> Int { (Day(b)?.number ?? 0) - (Day(a)?.number ?? 0) }

/** Short and relative where that is clearer: Today, Friday, 5 Jan. */
public func formatDate(_ date: String, today: String) -> String {
    guard let day = Day(date) else { return date }
    switch daysBetween(today, date) {
    case 0: return "Today"
    case 1: return "Tomorrow"
    case -1: return "Yesterday"
    case 2...6: return dayNames[day.weekday]
    default:
        let short = "\(day.day) \(monthNames[day.month - 1].prefix(3))"
        return date.prefix(4) == today.prefix(4) ? short : "\(short) \(day.year)"
    }
}

/** Within a sentence: today, Friday, 5 Jan. */
public func inText(_ date: String, today: String) -> String {
    let text = formatDate(date, today: today)
    return ["Today", "Tomorrow", "Yesterday"].contains(text) ? text.lowercased() : text
}

public func localTime(_ at: Date = Date(), zone: TimeZone = .current) -> String {
    let parts = gregorian(zone).dateComponents([.hour, .minute], from: at)
    return clock(parts.hour!, parts.minute!)
}
/** How long a demo stays. Rounded down, so that it never promises too much. */
public func timeLeft(_ until: Int64, _ now: Int64) -> String {
    let minutes = Int((until - now) / 60_000)
    if minutes >= 72 * 60 { return plural(minutes / (24 * 60), "day") }
    if minutes >= 60 { return plural(minutes / 60, "hour") }
    return minutes >= 1 ? plural(minutes, "minute") : "less than a minute"
}

func clock(_ hour: Int, _ minute: Int) -> String { String(format: "%02d:%02d", hour, minute) }

/** In milliseconds. */
public func now() -> Int64 { Int64(Date().timeIntervalSince1970 * 1000) }
public func localDate(ms: Int64) -> String { localDate(Date(timeIntervalSince1970: Double(ms) / 1000)) }

public func formatTime(_ time: String, hour12: Bool) -> String {
    let parts = time.split(separator: ":").compactMap { Int($0) }
    guard hour12, parts.count == 2 else { return time }
    return "\((parts[0] + 11) % 12 + 1):\(String(format: "%02d", parts[1])) \(parts[0] < 12 ? "AM" : "PM")"
}

func makeDate(_ year: Int, _ month: Int, _ day: Int) -> String? {
    guard (0...9999).contains(year), (1...12).contains(month), day >= 1, day <= Day.length(year, month) else { return nil }
    return Day(year, month, day).text
}
func addMonths(_ date: String, _ months: Int) -> String { Day(date)?.adding(months: months).text ?? date }
func weekday(_ date: String) -> Int { Day(date)?.weekday ?? 0 }
func dayOf(_ date: String) -> Int { Int(date.suffix(2)) ?? 1 }
func monthStart(_ date: String) -> String { "\(date.prefix(8))01" }
func daysInMonth(_ date: String) -> Int { Day(date)?.monthLength ?? 30 }
/** Such as the second Monday in the month of a date, or the last with -1. */
func nthWeekday(_ date: String, _ nth: Int, _ day: Int) -> String { nthWeekday(Day(date)!, nth, day).text }

func ordinal(_ n: Int) -> String {
    let end = (11...13).contains(n % 100) ? "th" : [1: "st", 2: "nd", 3: "rd"][n % 10] ?? "th"
    return "\(n)\(end)"
}

/** Describe a recurrence rule, in words that quick add understands too. */
public func describeRule(_ rule: String) -> String {
    guard let end = endOf(rule), let day = Day(end) else { return describeRepeat(rule) }
    return "\(describeRepeat(withEnd(rule, nil))) until \(day.day) \(monthNames[day.month - 1].prefix(3)) \(day.year)"
}

private func describeRepeat(_ rule: String) -> String {
    let parts = ruleParts(rule)
    let interval = parts["INTERVAL"].flatMap { Int($0) } ?? 1
    let every = parts["FLEX"] != nil ? "about every" : parts["FROM"] == "DONE" ? "every!" : "every"
    let unit = ["DAILY": "day", "WEEKLY": "week", "MONTHLY": "month", "YEARLY": "year"][parts["FREQ"] ?? ""] ?? "day"
    let period = interval == 1 ? "\(every) \(unit)" : "\(every) \(interval) \(unit)s"
    if let byDay = parts["BYDAY"] {
        if byDay == "MO,TU,WE,TH,FR", interval == 1 { return "\(every) weekday" }
        if let nth = Int(byDay.dropLast(2)), let index = dayCodes.firstIndex(of: String(byDay.suffix(2))) {
            let day = "\([1: "first", 2: "second", 3: "third", 4: "fourth"][nth] ?? "last") \(dayNames[index])"
            return interval == 1 ? "\(every) \(day) of the month" : "\(period) on the \(day)"
        }
        let days = byDay.split(separator: ",").compactMap { dayCodes.firstIndex(of: String($0)) }.map { String(dayNames[$0].prefix(3)) }.joined(separator: ", ")
        return interval == 1 ? "\(every) \(days)" : "\(period) on \(days)"
    }
    if let day = parts["BYMONTHDAY"], parts["FREQ"] == "MONTHLY" { return "\(period) on the \(day == "-1" ? "last day" : ordinal(Int(day) ?? 1))" }
    return period
}

/** Such as Friday 1 January. */
public func formatLongDate(_ date: String) -> String {
    guard let day = Day(date) else { return date }
    return "\(dayNames[day.weekday]) \(day.day) \(monthNames[day.month - 1])"
}
