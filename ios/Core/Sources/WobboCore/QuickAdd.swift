// Understands task details typed as text, such as
// "Pay rent every month on the 1st at 9:00 #Home @money p1 +anna".
// The server, the website and the Android app do the same, see `web/src/lib/quickadd.ts`.
// All of them are tested with the same cases.

import Foundation

/** A piece of text, counted in UTF-16 like the other apps do. */
public struct Span: Codable, Sendable, Equatable {
    public var start: Int
    public var end: Int
    public init(start: Int, end: Int) {
        self.start = start
        self.end = end
    }
    func overlaps(_ from: Int, _ to: Int) -> Bool { from < end && to > start }
}

/** What typed text can refer to. */
public struct QuickContext: Sendable {
    public var today: String
    /** Current time as `HH:MM`, to move times that have passed to tomorrow. */
    public var now: String?
    public var projects: [Project] = []
    public var sections: [ProjectSection] = []
    public var members: [String: [Member]] = [:]
    /** Where the task goes unless the text says otherwise. */
    public var projectId: String?
    public var waiting = true
    public var flexible = true
    public var ignored: [Span] = []
    /** What can be referred to with `&`. Only asked for when there is one in the text. */
    public var tasks: @Sendable () -> [Task] = { [] }
    /** Those that the text has already, which are meant before others with the same name. */
    public var refs: [Task] = []
    /** What to put in the name for a task that it mentions, instead of what that is called. */
    public var link: (@Sendable (Task) -> String)?
    /** Whether it can wait for another task in its project, without going in circles. */
    public var canWait: @Sendable (String) -> Bool = { _ in true }
}

public struct QuickMatch: Sendable, Equatable, Identifiable {
    public enum Kind: Sendable { case wait, `repeat`, date, time, priority, project, section, label, person, task }
    public let kind: Kind
    public let start: Int
    public let end: Int
    public let text: String
    public var id: Int { start }
    public var span: Span { Span(start: start, end: end) }
}

public struct Parsed: Sendable {
    public var content: String
    public var dueDate: String?
    public var dueTime: String?
    public var recurrence: String?
    public var waitUntil: String?
    public var priority: Int?
    public var projectId: String?
    public var sectionId: String?
    public var assigneeId: String?
    public var labels: [String] = []
    public var matches: [QuickMatch] = []
    public var waitsFor: String?
    /** Other tasks that it only mentions. Their names stay part of the text. */
    public var refs: [Task] = []

    /** What to send for a new task. */
    public var fields: Fields {
        var all: Fields = ["content": .string(content), "due_date": JSON(dueDate), "due_time": JSON(dueTime), "recurrence": JSON(recurrence), "wait_until": JSON(waitUntil), "waits_for": JSON(waitsFor), "project_id": JSON(projectId), "section_id": JSON(sectionId), "assignee_id": JSON(assigneeId)]
        if let priority { all["priority"] = JSON(priority) }
        if !labels.isEmpty { all["labels"] = JSON(labels) }
        return all.filter { $0.value != .null }
    }
}

private let day = "(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?"
private let month = "(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)"
private let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]

/** A century, which the server accepts as well. */
private let most = ["day": 36_500, "week": 5_200, "month": 1_200, "year": 100]

/** Makes a schedule flexible, like “~” and “or so” do. */
private let roughly = "(?:about|roughly|around)"

/** Between the days in a list. */
private let and = "(?:,(?: )?(?:and )?| and | & )"
private let numbers = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]
private let number = numbers.joined(separator: "|")

/** What a sentence can go on with right after a word. */
private let punctuation = "[,.;:!?]"

/** Where a word ends. */
private let end = "(?=\(punctuation)*(?:\\s|\\z))"

/** What has to follow words that also mean something else, such as “sun” and “daily”: the end, or another detail. */
private let detail = "(?=[.!?]*\\s*\\z| (?:at |@|#|/|\\+|p[1-4]\(end)|\\d{1,2}(?::\\d|(?: )?[ap]m)|every |each |wait |hide ))"
private let nth = "(\\d{1,2})(?:st|nd|rd|th)"

/** Which one of the month, with the last as -1. */
private let places = ["first": 1, "1st": 1, "second": 2, "2nd": 2, "third": 3, "3rd": 3, "fourth": 4, "4th": 4, "last": -1]
private let place = "(first|1st|second|2nd|third|3rd|fourth|4th|last)"
private let period = "(?:morning|afternoon|evening|night)s?"

/** Such as “evening” after a day. */
private let part = "(?: \(period)\(detail))?"

/** Whether a rule by month says on which day. */
private let ownDay = "\\d(?:st|nd|rd|th)(?!\\s+month)|(?:first|last)\\s+day"

/** In front of a date that says more. Not that of a repeat. */
private let onDay = "(?<!every\\s)(?<!each\\s)(?<!and\\s)(?<!next\\s)(?<!black\\s)(?<!good\\s)(?:this |coming |this coming )?\(day),? "

/** Such as “apr 15”, “april 15th”, “15 apr” and “15th of april”. */
private let monthDay = "(?:(\(month)) (?:the )?(\\d{1,2})(?:st|nd|rd|th)?(?! (?:miles|km|kilometers|meters|people|times|laps|minutes|hours|days|weeks|months|years)\(end))|(\\d{1,2})(?:st|nd|rd|th)? (?:of )?(\(month)))"

/** Such as “3”, “three” and “other”, or one without. */
private func count(_ text: String?) -> Int {
    let word = text?.lowercased() ?? "a"
    if let index = numbers.firstIndex(of: word) { return index + 1 }
    if word == "a" || word == "an" { return 1 }
    // A couple of.
    if word == "other" || word == "second" || word.hasPrefix("a") { return 2 }
    return word == "third" ? 3 : Int(word.prefix { $0.isASCII && $0.isNumber }) ?? 0
}

private func dayIndex(_ text: String) -> Int { ["mo", "tu", "we", "th", "fr", "sa", "su"].firstIndex(of: String(text.prefix(2)).lowercased()) ?? 0 }
private func monthNumber(_ text: String) -> Int { (months.firstIndex(of: String(text.prefix(3)).lowercased()) ?? 0) + 1 }

/** The first day matching a weekday, on or after a date. */
private func nextWeekday(_ from: String, _ day: Int) -> String { addDays(from, (day - weekday(from) + 7) % 7) }

private func nextMonthDay(_ from: String, _ day: Int) -> String {
    var month = Day(monthStart(from))!
    while true {
        let date = Day(month.year, month.month, day == -1 ? month.monthLength : min(day, month.monthLength)).text
        if date >= from { return date }
        month = month.adding(months: 1)
    }
}

/** Up to eight years ahead, for February 29. */
private func nextYearDay(_ from: String, _ month: Int, _ day: Int) -> String? {
    for year in 0...8 { if let date = makeDate(Int(from.prefix(4))! + year, month, day), date >= from { return date } }
    return nil
}

private struct Repeating: Sendable {
    let rule: String
    let start: String
}
private typealias Groups = [String?]
private typealias Reader<T> = @Sendable (Groups, String) -> T?

private struct Rule: Sendable {
    let pattern: String
    /** Instead of following “every”. */
    let instead: Bool
    /** Given the groups and today. */
    let read: Reader<Repeating>

    init(_ pattern: String, instead: Bool = false, read: @escaping Reader<Repeating>) {
        self.pattern = pattern
        self.instead = instead
        self.read = read
    }
}

private let long = "(?:mon|tues|wednes|thurs|fri|satur|sun)days"
private let workdays: Reader<Repeating> = { _, today in Repeating(rule: "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", start: weekday(today) > 4 ? nextWeekday(today, 0) : today) }

private func withInterval(_ rule: String, _ interval: Int) -> String { interval > 1 ? "\(rule);INTERVAL=\(interval)" : rule }

private func monthly(_ interval: Int, _ day: Int, _ today: String) -> Repeating? {
    day == 0 || day > 31 ? nil : Repeating(rule: "\(withInterval("FREQ=MONTHLY", interval));BYMONTHDAY=\(day)", start: nextMonthDay(today, day))
}

/** Such as on the first monday. */
private func monthlyOn(_ interval: Int, _ place: String, _ day: String, _ today: String) -> Repeating {
    let nth = places[place.lowercased()]!, index = dayIndex(day)
    let first = nthWeekday(today, nth, index)
    return Repeating(
        rule: "\(withInterval("FREQ=MONTHLY", interval));BYDAY=\(nth)\(dayCodes[index])",
        start: first >= today ? first : nthWeekday(addMonths(monthStart(today), 1), nth, index)
    )
}

private func weekly(_ interval: Int, _ list: String, _ today: String) -> Repeating {
    let days = Set(matches(day, list).map { dayIndex($0.text) }).sorted()
    return Repeating(rule: "\(withInterval("FREQ=WEEKLY", interval));BYDAY=\(days.map { dayCodes[$0] }.joined(separator: ","))", start: days.map { nextWeekday(today, $0) }.min() ?? today)
}

private let repeats: [Rule] = [
    // Before “every month”, which these contain.
    Rule("(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?(?:\(nth)(?: day)?|(first|last) day) of (?:every|each) month", instead: true) { groups, today in
        monthly(1, groups[1].map { $0.lowercased() == "last" ? -1 : 1 } ?? Int(groups[0]!)!, today)
    },
    Rule("(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?\(place) (\(day)) of (?:every|each) month", instead: true) { groups, today in monthlyOn(1, groups[0]!, groups[1]!, today) },
    // “Every second friday” is every other one.
    Rule("(?!second (?!\(day) of ))\(place) (\(day))(?!\(and)\(day)\(end))(?: of (?:the|every|each) month)?") { groups, today in monthlyOn(1, groups[0]!, groups[1]!, today) },
    Rule("(?:weekday|workday)s?\(part)", read: workdays),
    Rule("on (?:weekday|workday)s", instead: true, read: workdays),
    Rule("weekend") { _, today in Repeating(rule: "FREQ=WEEKLY;BYDAY=SA", start: nextWeekday(today, 5)) },
    // Before days of the month, as “every 15th apr” starts with one of those.
    Rule("(?:year on (?:the )?)?\(monthDay)") { groups, today in
        nextYearDay(today, monthNumber((groups[0] ?? groups[3])!), Int((groups[1] ?? groups[2])!)!).map { Repeating(rule: "FREQ=YEARLY", start: $0) }
    },
    // Before single days, as this also starts with a number.
    Rule("\(nth)(?! (?:\(day)|weeks?|months?|years?)\(end))(?: day)?(?: of (?:the|every|each) month)?") { groups, today in monthly(1, Int(groups[0]!)!, today) },
    Rule("last day(?: of (?:the|every) month)?") { _, today in monthly(1, -1, today) },
    Rule("(?:(other|second|third|\(number)|\\d{1,5}(?:st|nd|rd|th)?) )?(day|week|month|year)s?(?: on (?:the )?(?:\(place) (\(day))|\(nth)|(last day)|(\(day)(?:\(and)\(day))*)\(part)))?") { groups, today in
        let interval = count(groups[0]), unit = groups[1]!.lowercased()
        if interval < 1 || interval > most[unit]! { return nil }
        if let place = groups[2] { return unit == "month" ? monthlyOn(interval, place, groups[3]!, today) : nil }
        if let days = groups[6] { return unit == "week" ? weekly(interval, days, today) : nil }
        if groups[4] != nil || groups[5] != nil { return unit == "month" ? monthly(interval, groups[5] != nil ? -1 : Int(groups[4]!)!, today) : nil }
        if unit == "month" { return monthly(interval, dayOf(today), today) }
        return Repeating(rule: withInterval("FREQ=\(["day": "DAILY", "week": "WEEKLY", "year": "YEARLY"][unit]!)", interval), start: today)
    },
    // Not “every morning and evening”, nor “every night owl”.
    Rule("\(period)(?!\(and)(?:noon|\(period))\(end))(?! (?:owls?|shifts?|bus|train)\(end))") { _, today in Repeating(rule: "FREQ=DAILY", start: today) },
    Rule("(?:(other|second) )?(\(day)(?:\(and)\(day))*)\(part)") { groups, today in weekly(groups[0] != nil ? 2 : 1, groups[1]!, today) },
    Rule("quarter") { _, today in monthly(3, dayOf(today), today) },
    Rule("on (\(long)(?:\(and)\(long))*)", instead: true) { groups, today in weekly(1, groups[0]!, today) },
    // Not a “weekly report”, nor “the daily”.
    Rule("(?:once (?:a|per) (day|week|month|year)|(?<=\\S\\s)(?<!the\\s)(daily|weekly|monthly|yearly|annually)\(detail))", instead: true) { groups, today in
        switch (groups[0] ?? groups[1])!.lowercased().first {
        case "m": monthly(1, dayOf(today), today)
        case "d": Repeating(rule: "FREQ=DAILY", start: today)
        case "w": Repeating(rule: "FREQ=WEEKLY", start: today)
        default: Repeating(rule: "FREQ=YEARLY", start: today)
        }
    },
]

/** Those that say exactly which day. */
private let written: [(pattern: String, read: Reader<String>)] = [
    ("(\\d{4})-(\\d{1,2})-(\\d{1,2})", { groups, _ in makeDate(Int(groups[0]!)!, Int(groups[1]!)!, Int(groups[2]!)!) }),
    ("(\\d{1,2})([-.])(\\d{1,2})\\2(\\d{4})", { groups, _ in makeDate(Int(groups[3]!)!, Int(groups[2]!)!, Int(groups[0]!)!) }),
    ("\(monthDay)(?:,? (\\d{4}))?", { groups, today in
        let month = monthNumber((groups[0] ?? groups[3])!), day = Int((groups[1] ?? groups[2])!)!
        return groups[4].map { makeDate(Int($0)!, month, day) } ?? nextYearDay(today, month, day)
    }),
]

private let earlyDates: [(pattern: String, read: Reader<String>)] = [
    // Before what they contain.
    ("(?:the )?day after tomorrow", { _, today in addDays(today, 2) }),
    ("(?:next week (?:on )?(\(day))|(\(day)) next week)", { groups, today in addDays(today, 7 - weekday(today) + dayIndex((groups[0] ?? groups[1])!)) }),
    ("next weekend", { _, today in addDays(today, 7 - weekday(today) + 5) }),
    ("(?:eod|(?:at )?(?:the )?end of (?:(?:the|this) )?day)", { _, today in today }),
    // The one for work.
    ("(?:at )?(?:the )?end of (?:(?:the|this) )?week", { _, today in nextWeekday(today, 4) }),
    ("(?:eom|(?:at )?(?:the )?end of (?:(?:the|this) )?month)", { _, today in nextMonthDay(today, -1) }),
    ("(?:at )?(?:the )?end of next month", { _, today in nextMonthDay(addMonths(monthStart(today), 1), -1) }),
    ("(?:at )?(?:the )?end of (?:(?:the|this) )?year", { _, today in "\(today.prefix(4))-12-31" }),
    ("(?:today|tonight|this (?:morning|afternoon|evening))", { _, today in today }),
    ("(?:tomorrow|tmrw?)\(part)", { _, today in addDays(today, 1) }),
    ("next year", { _, today in makeDate(Int(today.prefix(4))! + 1, 1, 1) }),
    ("next week", { _, today in addDays(today, 7 - weekday(today)) }),
    ("next month", { _, today in addMonths(monthStart(today), 1) }),
    ("(?:this |the )?weekend", { _, today in nextWeekday(today, 5) }),
    ("next (\(day))\(part)", { groups, today in addDays(today, 7 - weekday(today) + dayIndex(groups[0]!)) }),
    ("in (\\d{1,5}|an?|a couple of|\(number)) (day|week|month|year)s?(?:'? time)?", { groups, today in
        // Zero counts as one, like “a”.
        let much = max(1, count(groups[0])), name = groups[1]!.lowercased()
        if much > most[name]! { return nil }
        switch name {
        case "day": return addDays(today, much)
        case "week": return addDays(today, much * 7)
        case "year": return addMonths(today, much * 12)
        default: return addMonths(today, much)
        }
    }),
]

private let lateDates: [(pattern: String, read: Reader<String>)] = [
    // Before single days. Not “sun hats”, “in the sun” and “Black Friday”.
    ("(?:(?:this |coming |this coming )(\(day))|(?<!the\\s)(?<!in\\s)(?<!black\\s)(?<!good\\s)(?:(sun|sat|wed)\(detail)|(?!(?:sun|sat|wed)\(end))(\(day))))\(part)", { groups, today in
        nextWeekday(addDays(today, 1), dayIndex(groups.compactMap { $0 }[0]))
    }),
]

private let dates: [(pattern: String, read: Reader<String>)] = {
    // A weekday in front of it says nothing new. On its own too, as it can belong to a repeat.
    let after: [(pattern: String, read: Reader<String>)] = written.map { (pattern: onDay + $0.pattern, read: $0.read) }
    return earlyDates + after + written + lateDates
}()

/** A single pattern to look for. */
private func only<T>(_ pattern: String, _ read: @escaping Reader<T>) -> [(pattern: String, read: Reader<T>)] { [(pattern, read)] }

private let at = "(?:at |@(?: )?)"
private let times = [
    "\(at)?(\\d{1,2})(?::(\\d{2}))?\\s?([ap]m|[ap]\\.m\\.)",
    "\(at)?(\\d{1,2}):(\\d{2})(?:\\s?(?:hrs?|h))?",
    "(?<!look\\s)(?<!looking\\s)at (\\d{1,2})(?:h|\\s?o'?clock)?",
    "\(at)(\\d{1,2})[.h](\\d{2})",
    "at (noon)",
].joined(separator: "|")

/** Such as “in half an hour”. */
private let soon = "in (?:(\\d{1,4}|\(number)) (?:minute|min)s?|(half an|\\d{1,3}|an|\(number)) (?:hour|hr)s?|(\\d{1,3})(?:h|hrs?))"

private func parseTime(_ groups: Groups) -> String? {
    if groups[8] != nil { return "12:00" }
    var hour = Int((groups[0] ?? groups[3] ?? groups[5] ?? groups[6])!)!
    let minute = Int(groups[1] ?? groups[4] ?? groups[7] ?? "0")!
    if let half = groups[2] {
        guard (1...12).contains(hour) else { return nil }
        hour = hour % 12 + (half.lowercased().hasPrefix("p") ? 12 : 0)
    }
    return hour < 24 && minute < 60 ? clock(hour, minute) : nil
}

private let late = "(?:to(night)|(night)s?|evenings?|afternoons?)\\z"
private let bareHour = "^at\\s+\\d{1,2}(?:\\s?o'?clock)?\\z"
private let rough = "^(?:once\\s+)?\(roughly)|^(?:once\\s+)?\\S+\\s+(?:~|\(roughly))|\\sso\\z"

// Regular expressions, which are used again for every letter that is typed.

private final class Patterns: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [String: NSRegularExpression] = [:]

    func get(_ pattern: String) -> NSRegularExpression {
        lock.withLock {
            if let known = all[pattern] { return known }
            // All of them are in this file, so a mistake shows up in every test.
            // Here it's any digit there is, such as Arabic ones, while only these can be read.
            let made = try! NSRegularExpression(pattern: pattern.replacingOccurrences(of: "\\d", with: "[0-9]"), options: .caseInsensitive)
            all[pattern] = made
            return made
        }
    }
}
private let patterns = Patterns()

private struct Found {
    let text: String
    let groups: Groups
    let start: Int
    let end: Int
}

private func matches(_ pattern: String, _ text: String) -> [Found] {
    let whole = text as NSString
    return patterns.get(pattern).matches(in: text, range: NSRange(location: 0, length: whole.length)).map { match in
        let groups = (1..<max(1, match.numberOfRanges)).map { match.range(at: $0).location == NSNotFound ? nil : whole.substring(with: match.range(at: $0)) }
        return Found(text: whole.substring(with: match.range), groups: groups, start: match.range.location, end: match.range.location + match.range.length)
    }
}
private func has(_ pattern: String, _ text: String) -> Bool { !matches(pattern, text).isEmpty }
private func replace(_ pattern: String, in text: String, by new: String) -> String {
    patterns.get(pattern).stringByReplacingMatches(in: text, range: NSRange(location: 0, length: (text as NSString).length), withTemplate: new)
}

/** Find whole words matching a pattern. */
private func find(_ text: String, _ pattern: String) -> [Found] {
    matches("(?<!\\S)(?:\(pattern.replacingOccurrences(of: " ", with: "\\s+")))(?=\(punctuation)*(?:\\s|\\z))", text)
}

private func trimEnd(_ text: String) -> String { replace("\\s+\\z", in: text, by: "") }

/** What is left without some pieces, in order. Doesn't leave a comma on its own. */
private func without(_ text: String, _ pieces: [(span: Span, instead: String?)]) -> String {
    let whole = text as NSString
    var rest = "", from = 0
    for (piece, instead) in pieces {
        rest += whole.substring(with: NSRange(location: from, length: max(0, piece.start - from))) + (instead ?? "")
        from = piece.end
        if instead != nil { continue }
        let mark = matches("^\(punctuation)*", whole.substring(from: piece.end)).first?.text ?? ""
        if mark.isEmpty { continue }
        rest = trimEnd(rest)
        if rest.isEmpty || has("\(punctuation)\\z", rest) { from += mark.utf16.count }
    }
    let end = whole.substring(from: from)
    return !pieces.isEmpty && end.allSatisfy(\.isWhitespace) ? replace("[,;:]+\\z", in: trimEnd(rest), by: "") : rest + end
}

private struct Parser {
    let text: String
    let context: QuickContext
    var matches: [QuickMatch] = []
    /** What had a meaning but was followed by another of its kind. Parts of it have none. */
    var passed: [Span] = []
    var whole: NSString { text as NSString }

    func first(_ kind: QuickMatch.Kind) -> QuickMatch? { matches.first { $0.kind == kind } }

    /** Also not a part of it, so “friday” doesn't take over from “every friday”. */
    func dismissed(_ start: Int, _ end: Int) -> Bool { context.ignored.contains { start >= $0.start && end <= $0.end } }

    /** Claim a piece of text, unless it is taken or the user said to ignore it. */
    mutating func claim(_ kind: QuickMatch.Kind, _ start: Int, _ end: Int) -> Bool {
        if dismissed(start, end) || matches.contains(where: { $0.span.overlaps(start, end) }) { return false }
        matches.append(QuickMatch(kind: kind, start: start, end: end, text: whole.substring(with: NSRange(location: start, length: end - start))))
        return true
    }

    /**
     * Claim the last text that means something, as people correct themselves by
     * typing on. Where patterns overlap, the first one is right.
     */
    mutating func last<T>(_ kind: QuickMatch.Kind, _ patterns: [(pattern: String, read: Reader<T>)]) -> T? {
        var found: [(span: Span, value: T)] = []
        for (pattern, read) in patterns {
            for match in find(text, pattern) {
                let start = match.start, end = match.end
                if dismissed(start, end) || matches.contains(where: { $0.span.overlaps(start, end) }) || passed.contains(where: { $0.overlaps(start, end) }) || found.contains(where: { $0.span.overlaps(start, end) }) { continue }
                if let value = read(match.groups, match.text) { found.append((Span(start: start, end: end), value)) }
            }
        }
        guard let best = found.max(by: { $0.span.start < $1.span.start }) else { return nil }
        _ = claim(kind, best.span.start, best.span.end)
        passed += found.map(\.span)
        return best.value
    }

    /** Find the last name after a symbol. Names may contain spaces, the longest wins. */
    mutating func named<T>(_ kind: QuickMatch.Kind, _ symbol: String, _ options: [T], _ names: (T) -> [String]) -> T? {
        let candidates = options.flatMap { option in names(option).filter { !$0.isEmpty }.map { (name: $0, option: option) } }.enumerated()
            .sorted { ($1.element.name.utf16.count, $0.offset) < ($0.element.name.utf16.count, $1.offset) }.map(\.element)
        guard !candidates.isEmpty else { return nil }
        for start in matches(before: symbol).reversed() {
            for (name, option) in candidates where isNext(name, start + 1) {
                if claim(kind, start, start + 1 + (name as NSString).length) { return option }
                break
            }
        }
        return nil
    }

    /** Whether a name is at this place, and ends there. */
    func isNext(_ name: String, _ from: Int) -> Bool {
        let length = (name as NSString).length
        return from + length <= whole.length && whole.compare(name, options: [.caseInsensitive, .literal], range: NSRange(location: from, length: length)) == .orderedSame
            && has("^\(punctuation)*(?:\\s|\\z)", whole.substring(from: from + length))
    }

    /** Where a symbol starts a word. */
    func matches(before symbol: String) -> [Int] { WobboCore.matches("(?<!\\S)\\\(symbol)", text).map(\.start) }
}

/** When there is no name in front of it, where “weekly” can only be a repeat. */
public func parseDate(_ text: String, _ context: QuickContext) -> Parsed { parse(has("^\\s*(?:daily|weekly|monthly|yearly|annually)\\b", text) ? "- \(text)" : text, context) }

public func parse(_ text: String, _ context: QuickContext) -> Parsed {
    var parser = Parser(text: text, context: context)
    let today = context.today
    func dated(_ before: String, _ accept: @escaping @Sendable (String) -> Bool = { _ in true }) -> [(pattern: String, read: Reader<String>)] {
        // The one with a reference to a group doesn't have others before it.
        dates.map { each in ("\(before)\(each.pattern)", { groups, _ in each.read(groups, today).flatMap { accept($0) ? $0 : nil } }) }
    }

    // First, as the name of a task can have anything in it.
    var mentions: [(start: Int, at: Int, end: Int, task: Task, waits: Bool)] = []
    if text.contains("&") {
        func named(_ tasks: [Task]) -> [(name: String, task: Task)] { tasks.map { ($0.typedName, $0) }.filter { !$0.0.isEmpty } }
        let known = named(context.refs)
        let tasks = context.tasks()
        for at in parser.matches(before: "&") {
            let old = known.first { parser.isNext($0.name, at + 1) }
            // The longest one, if possible in this project. There can be many, so first by what they start with.
            let letter = parser.whole.substring(from: at + 1).first.map { String($0).lowercased() }
            let fitting = letter == nil ? [] : named(tasks.filter { $0.canStart(with: letter!) }).filter { parser.isNext($0.name, at + 1) }
            let longest = fitting.map(\.name.utf16.count).max(), best = fitting.filter { $0.name.utf16.count == longest }
            let other = best.first { $0.task.projectId == context.projectId } ?? best.first
            let isOld = old.map { old in other.map { $0.name.utf16.count <= old.name.utf16.count } ?? true } ?? false
            guard let found = isOld ? old : other else { continue }
            let end = at + 1 + found.name.utf16.count
            let wait = !isOld && context.waiting && context.canWait(found.task.id) ? matches("(?<!\\S)(?:wait|hide)\\s+(?:until|till)\\s+\\z", parser.whole.substring(to: at)).first : nil
            if parser.claim(wait == nil ? .task : .wait, wait?.start ?? at, end) { mentions.append((wait?.start ?? at, at, end, found.task, wait != nil)) }
        }
    }

    // Before other dates, which it contains.
    let waits = dated("(?:wait|hide) (?:until|till) (?:on )?") { $0 > today }
    var waitUntil: String?
    if context.waiting { waitUntil = parser.last(.wait, waits) }
    // Then it's just text, rather than a date to do it on.
    else { for (pattern, read) in waits { parser.passed += find(text, pattern).filter { read($0.groups, "") != nil }.map { Span(start: $0.start, end: $0.end) } } }

    let flexible = context.flexible
    let repeating: [(pattern: String, read: Reader<Repeating>)] = repeats.map { rule in
        // The first group is for “every!”.
        let pattern = rule.instead ? "(\\b\\B)?\(rule.pattern)" : "(?:once )?(?:\(roughly) )?(?:every|each)(!)? (?:~(?: )?|\(roughly) )?\(rule.pattern)(?: or so)?"
        return (pattern, { groups, found in
            guard let result = rule.read(Array(groups.dropFirst()), today) else { return nil }
            let loose = flexible && has(rough, found) ? flexibleRule(result.rule) : nil
            return Repeating(rule: loose ?? result.rule + (groups[0] != nil ? ";FROM=DONE" : ""), start: result.start)
        })
    }
    let found = parser.last(.repeat, repeating)
    var recurrence = found?.rule
    var until: String?
    if let repeated = parser.first(.repeat) {
        // Only after what it's about, unlike “open until friday every week”.
        let before = Span(start: 0, end: repeated.end)
        parser.passed.append(before)
        until = parser.last(.repeat, dated("(?<!wait\\s)(?<!hide\\s)(?:until|till|ending|ends) (?:on )?"))
        if let index = parser.passed.firstIndex(of: before) { parser.passed.remove(at: index) }
    }
    // Not “the 15th floor”.
    let onDay: (pattern: String, read: Reader<String>) = ("(?<!week\\s)(?<!weeks\\s)(?:due|(?:due )?(?:on|by|from|starting)) (?:the )?\(nth)\(detail)", { groups, _ in monthly(1, Int(groups[0]!)!, today)?.start })
    var dueDate = parser.last(.date, dated("(?:(?:due )?(?:(?:on|by|from|starting) )?)") + [onDay]) ?? found?.start
    let dayMatch = parser.first(.date), repeatMatch = parser.first(.repeat)
    // “Every month from feb 1” is on the 1st, not on the day that it is now.
    if dayMatch != nil, let repeatMatch, let rule = recurrence, !has(ownDay, repeatMatch.text) { recurrence = replace("BYMONTHDAY=\\d+", in: rule, by: "BYMONTHDAY=\(dayOf(dueDate!))") }
    if let rule = recurrence, let until { recurrence = withEnd(rule, until) }
    var dueTime = parser.last(.time, only(times) { groups, _ in parseTime(groups) })
    if let dayMatch, dueTime == nil {
        // Only right after a date, unlike “High Noon”.
        let noon = find(text, "noon").first { noon in
            let from = noon.start > dayMatch.start ? min(dayMatch.end, noon.start) : noon.end
            let to = noon.start > dayMatch.start ? noon.start : max(noon.end, dayMatch.start)
            return (text as NSString).substring(with: NSRange(location: from, length: to - from)).allSatisfy(\.isWhitespace) && !parser.dismissed(noon.start, noon.end)
        }
        if let noon, parser.claim(.time, noon.start, noon.end) { dueTime = "12:00" }
    }
    let typedTime = parser.first(.time)?.text ?? ""
    // “Tonight at 8” is not in the morning.
    if let evening = matches(late, (dayMatch ?? repeatMatch)?.text ?? "").first, let time = dueTime {
        let hour = Int(time.prefix(2))!
        if !typedTime.lowercased().contains("m"), hour > (evening.groups[1] != nil ? 4 : 0), hour < 12 { dueTime = "\(hour + 12)\(time.dropFirst(2))" }
    }
    // “At 5” in the afternoon isn't early in the morning, that has passed.
    if let now = context.now, let time = dueTime, recurrence == nil, dueDate == today, time <= now, has(bareHour, typedTime) {
        let later = "\(Int(time.prefix(2))! + 12)\(time.dropFirst(2))"
        if later > now, later < "24" { dueTime = later }
    }
    if let now = context.now, dueDate == nil, dueTime == nil {
        let found: (String, String)? = parser.last(.date, only(soon) { groups, _ in
            let hours = groups[1] ?? groups[2]
            let more = groups[0].map { count($0) } ?? (hours!.lowercased().hasPrefix("half") ? 30 : count(hours) * 60)
            let total = Int(now.prefix(2))! * 60 + Int(now.suffix(2))! + more
            return (addDays(today, total / 1440), clock(total / 60 % 24, total % 60))
        })
        if let found { (dueDate, dueTime) = found }
    }
    if let time = dueTime, dueDate == nil { dueDate = context.now.map { time <= $0 } == true ? addDays(today, 1) : today }

    let priority: Int? = parser.last(.priority, only("(?<!the\\s)p([1-4])(?! (?:of|bus|parking|garage|car park|level|visa|form)\(end))") { groups, _ in Int(groups[0]!) })
    var labels: [String] = []
    for found in find(text, "@([^\\s@]*[^\\s@,.;:!?])") {
        let label = found.groups[0]!
        if label.unicodeScalars.count <= 60, parser.claim(.label, found.start, found.end), !labels.contains(label) { labels.append(label) }
    }

    let projectId = parser.named(.project, "#", context.projects) { [$0.name] }?.id
    var sectionId: String?, assigneeId: String?
    if let place = projectId ?? context.projectId {
        sectionId = parser.named(.section, "/", context.sections.filter { $0.projectId == place }) { [$0.name] }?.id
        assigneeId = parser.named(.person, "+", context.members[place] ?? []) { [$0.name, String($0.name.prefix { $0 != " " }), $0.email] }?.id
    }
    // Only for one in the same project. Otherwise it's just mentioned.
    let awaited = mentions.last { $0.waits }
    let mentioned = mentions.filter { $0.at != awaited?.at }
    for mention in mentioned {
        let index = parser.matches.firstIndex { $0.start == mention.start }!
        parser.matches[index] = QuickMatch(kind: .task, start: mention.at, end: mention.end, text: parser.whole.substring(with: NSRange(location: mention.at, length: mention.end - mention.at)))
    }
    let ordered = parser.matches.sorted { $0.start < $1.start }
    let pieces = ordered.map { match -> (Span, String?) in
        guard match.kind == .task, let other = mentioned.first(where: { $0.at == match.start }) else { return (match.span, nil) }
        // Without the symbol, the name of another task is just text.
        return context.link.map { (match.span, $0(other.task)) } ?? (Span(start: match.start, end: match.start + 1), nil)
    }
    let content = replace("\\s+", in: without(text, pieces), by: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    return Parsed(
        content: content, dueDate: dueDate, dueTime: dueTime, recurrence: recurrence, waitUntil: waitUntil, priority: priority,
        projectId: projectId, sectionId: sectionId, assigneeId: assigneeId, labels: labels, matches: ordered, waitsFor: awaited?.task.id,
        refs: mentioned.reduce(into: []) { all, each in if !all.contains(where: { $0.id == each.task.id }) { all.append(each.task) } }
    )
}

/** Keep ignoring the same words after an edit. */
public func moveIgnored(_ ignored: [Span], before: String, after: String) -> [Span] {
    let old = Array(before.utf16), new = Array(after.utf16)
    // What was replaced.
    var from = 0
    while from < min(old.count, new.count), old[from] == new[from] { from += 1 }
    var same = 0
    while same < min(old.count, new.count) - from, old[old.count - 1 - same] == new[new.count - 1 - same] { same += 1 }
    let to = old.count - same, shift = new.count - old.count
    let typed = String(decoding: new[from..<(new.count - same)], as: UTF16.self)
    return ignored.compactMap { span in
        // Typing on at the end of a word.
        if span.end == from, to == from { return Span(start: span.start, end: span.end + typed.prefix { !$0.isWhitespace }.utf16.count) }
        if span.end <= from { return span }
        if span.start >= to { return Span(start: span.start + shift, end: span.end + shift) }
        // Changing a part of it, such as fixing a typo.
        if span.start <= from, to <= span.end, to - from < span.end - span.start { return Span(start: span.start, end: span.end + shift) }
        return nil
    }
}

/** The schedule of an existing task after typing something. */
public func reschedule(_ current: Schedule, _ parsed: Parsed, today: String) -> Schedule {
    let typed = Set(parsed.matches.map(\.kind))
    var date = !typed.isDisjoint(with: [.date, .repeat, .time]) ? parsed.dueDate : current.dueDate
    // A time says nothing about the date, and neither does something like "every
    // day", as opposed to "every Friday".
    // “Every month” is on the day of the date, as opposed to “every 15th”.
    let text = parsed.matches.first { $0.kind == .repeat }?.text ?? ""
    let rule = parsed.recurrence ?? ""
    let monthly = has("FREQ=MONTHLY.*BYMONTHDAY=\\d", rule) && !has(ownDay, text)
    // “Every 5 jan” has a date too, as opposed to “every 2 years”.
    let yearly = rule == "FREQ=YEARLY" && has("\\d", text) && !has("year|annual", text)
    let vague = !typed.contains(.date) && (!typed.contains(.repeat) || monthly || (!yearly && !rule.contains("BY")))
    var recurrence = parsed.recurrence ?? current.recurrence
    if vague, let due = current.dueDate, !typed.contains(.repeat) || due >= today {
        date = due
        if monthly { recurrence = replace("BYMONTHDAY=\\d+", in: recurrence!, by: "BYMONTHDAY=\(dayOf(due))") }
    }
    return Schedule(dueDate: date, dueTime: parsed.dueTime ?? current.dueTime, recurrence: recurrence)
}

/** Everything in a text that would be recognized, to leave it alone. */
public func recognized(_ text: String, _ context: QuickContext) -> [Span] {
    var context = context
    // Ignoring one can make way for another.
    while true {
        // Links to other tasks stay what they are.
        let found = parse(text, context).matches.filter { match in match.kind != .task || !context.refs.contains { "&\($0.typedName)" == match.text } }
        if found.isEmpty { return context.ignored }
        context.ignored += found.map(\.span)
    }
}
