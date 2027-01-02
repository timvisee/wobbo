// Understands task details typed as text, such as
// "Pay rent every month on the 1st at 9:00 #Home @money p1 +anna".
// The server and the website do the same, see `web/src/lib/quickadd.ts`. All of
// them are tested with the same cases.

package com.timvisee.wobbo.core

import kotlinx.serialization.Serializable

@Serializable
data class Span(val start: Int, val end: Int, /** Was there before typing, so a tap doesn't give it a meaning. */ val fixed: Boolean = false) {
    fun overlaps(from: Int, to: Int) = from < end && to > start
}

/** What typed text can refer to. */
data class Context(
    val today: String,
    /** Current time as `HH:MM`, to move times that have passed to tomorrow. */
    val now: String? = null,
    val projects: List<Project> = emptyList(),
    val sections: List<Section> = emptyList(),
    val people: (String) -> List<Member> = { emptyList() },
    /** Where the task goes unless the text says otherwise. */
    val projectId: String? = null,
    val waiting: Boolean = true,
    val flexible: Boolean = true,
    val ignored: List<Span> = emptyList(),
    /** What can be referred to with `&`. Only asked for when there is one in the text. */
    val tasks: () -> List<Task> = { emptyList() },
    /** Those that the text has already, which are meant before others with the same name. */
    val refs: List<Task> = emptyList(),
    /** What to put in the name for a task that it mentions, instead of what that is called. */
    val link: ((Task) -> String)? = null,
    /** Whether it can wait for another task in its project, without going in circles. */
    val canWait: (String) -> Boolean = { true },
)

enum class Kind { Wait, Repeat, Date, Time, Priority, Project, Section, Label, Person, Task }

data class Match(val kind: Kind, val start: Int, val end: Int, val text: String)

data class Parsed(
    val content: String,
    val dueDate: String? = null,
    val dueTime: String? = null,
    val recurrence: String? = null,
    val waitUntil: String? = null,
    val priority: Int? = null,
    val projectId: String? = null,
    val sectionId: String? = null,
    val assigneeId: String? = null,
    val labels: List<String> = emptyList(),
    val matches: List<Match> = emptyList(),
    val waitsFor: String? = null,
    /** Other tasks that it only mentions. Their names stay part of the text. */
    val refs: List<Task> = emptyList(),
)

private const val DAY = "(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?"
private const val MONTH = "(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)"
private val MONTHS = listOf("jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec")

/** A century, which the server accepts as well. */
private val MOST = mapOf("day" to 36_500, "week" to 5_200, "month" to 1_200, "year" to 100)

/** Makes a schedule flexible, like “~” and “or so” do. */
private const val ROUGHLY = "(?:about|roughly|around)"

/** Between the days in a list. */
private const val AND = "(?:,(?: )?(?:and )?| and | & )"
private val NUMBERS = listOf("one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten")
private val NUMBER = NUMBERS.joinToString("|")

/** What a sentence can go on with right after a word. */
private const val PUNCTUATION = "[,.;:!?]"

/** Where a word ends. */
private const val END = "(?=$PUNCTUATION*(?:\\s|\\z))"

/** What has to follow words that also mean something else, such as “sun” and “daily”: the end, or another detail. */
private const val DETAIL = "(?=[.!?]*\\s*\\z| (?:at |@|#|/|\\+|p[1-4]$END|\\d{1,2}(?::\\d|(?: )?[ap]m)|every |each |wait |hide ))"
private const val NTH = "(\\d{1,2})(?:st|nd|rd|th)"

/** Which one of the month, with the last as -1. */
private val PLACES = linkedMapOf("first" to 1, "1st" to 1, "second" to 2, "2nd" to 2, "third" to 3, "3rd" to 3, "fourth" to 4, "4th" to 4, "last" to -1)
private val PLACE = "(${PLACES.keys.joinToString("|")})"
private const val PERIOD = "(?:morning|afternoon|evening|night)s?"

/** Such as “evening” after a day. */
private const val PART = "(?: $PERIOD$DETAIL)?"

/** Whether a rule by month says on which day. */
private val OWN_DAY = Regex("\\d(?:st|nd|rd|th)(?!\\s+month)|(?:first|last)\\s+day", RegexOption.IGNORE_CASE)

/** In front of a date that says more. Not that of a repeat. */
private const val ON_DAY = "(?<!every\\s)(?<!each\\s)(?<!and\\s)(?<!next\\s)(?<!black\\s)(?<!good\\s)(?:this |coming |this coming )?$DAY,? "

/** Such as “apr 15”, “april 15th”, “15 apr” and “15th of april”. */
private const val MONTH_DAY =
    "(?:($MONTH) (?:the )?(\\d{1,2})(?:st|nd|rd|th)?(?! (?:miles|km|kilometers|meters|people|times|laps|minutes|hours|days|weeks|months|years)$END)|(\\d{1,2})(?:st|nd|rd|th)? (?:of )?($MONTH))"

/** Such as “3”, “three” and “other”, or one without. */
private fun count(text: String?): Int {
    val word = text?.lowercase() ?: "a"
    return when {
        word in NUMBERS -> NUMBERS.indexOf(word) + 1
        word == "a" || word == "an" -> 1
        // A couple of.
        word == "other" || word == "second" || word.startsWith("a") -> 2
        word == "third" -> 3
        else -> word.takeWhile { it.isDigit() }.toInt()
    }
}

private fun dayIndex(text: String) = listOf("mo", "tu", "we", "th", "fr", "sa", "su").indexOf(text.take(2).lowercase())
private fun monthNumber(text: String) = MONTHS.indexOf(text.take(3).lowercase()) + 1

/** The first day matching a weekday, on or after a date. */
private fun nextWeekday(from: String, day: Int) = addDays(from, (day - weekday(from) + 7) % 7)

private fun nextMonthDay(from: String, day: Int): String {
    var month = monthStart(from)
    while (true) {
        val last = daysInMonth(month)
        val date = month.toDate().withDayOfMonth(if (day == -1) last else minOf(day, last)).toString()
        if (date >= from) return date
        month = addMonths(month, 1)
    }
}

/** Up to eight years ahead, for February 29. */
private fun nextYearDay(from: String, month: Int, day: Int): String? =
    (0..8).firstNotNullOfOrNull { makeDate(from.take(4).toInt() + it, month, day)?.takeIf { date -> date >= from } }

private class Repeating(val rule: String, val start: String)
private typealias Groups = List<String?>

private class Rule(
    val pattern: String,
    /** Instead of following “every”. */
    val instead: Boolean = false,
    val read: (Groups, String) -> Repeating?,
)

private const val LONG = "(?:mon|tues|wednes|thurs|fri|satur|sun)days"
private val workdays = { _: Groups, today: String ->
    Repeating("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", if (weekday(today) > 4) nextWeekday(today, 0) else today)
}

private fun withInterval(rule: String, interval: Int) = if (interval > 1) "$rule;INTERVAL=$interval" else rule

private fun monthly(interval: Int, day: Int, today: String): Repeating? =
    if (day == 0 || day > 31) null else Repeating("${withInterval("FREQ=MONTHLY", interval)};BYMONTHDAY=$day", nextMonthDay(today, day))

/** Such as on the first monday. */
private fun monthlyOn(interval: Int, place: String, day: String, today: String): Repeating {
    val nth = PLACES.getValue(place.lowercase())
    val index = dayIndex(day)
    val first = nthWeekday(today, nth, index)
    return Repeating(
        "${withInterval("FREQ=MONTHLY", interval)};BYDAY=$nth${DAY_CODES[index]}",
        if (first >= today) first else nthWeekday(addMonths(monthStart(today), 1), nth, index),
    )
}

private val DAYS = Regex(DAY, RegexOption.IGNORE_CASE)
private fun weekly(interval: Int, list: String, today: String): Repeating {
    val days = DAYS.findAll(list).map { dayIndex(it.value) }.toSortedSet()
    return Repeating("${withInterval("FREQ=WEEKLY", interval)};BYDAY=${days.joinToString(",") { DAY_CODES[it] }}", days.minOf { nextWeekday(today, it) })
}

private val REPEATS = listOf(
    // Before “every month”, which these contain.
    Rule("(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?(?:$NTH(?: day)?|(first|last) day) of (?:every|each) month", true) { (nth, word), today ->
        monthly(1, if (word != null) (if (word.lowercase() == "last") -1 else 1) else nth!!.toInt(), today)
    },
    Rule("(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?$PLACE ($DAY) of (?:every|each) month", true) { (place, day), today -> monthlyOn(1, place!!, day!!, today) },
    // “Every second friday” is every other one.
    Rule("(?!second (?!$DAY of ))$PLACE ($DAY)(?!$AND$DAY$END)(?: of (?:the|every|each) month)?") { (place, day), today -> monthlyOn(1, place!!, day!!, today) },
    Rule("(?:weekday|workday)s?$PART", read = workdays),
    Rule("on (?:weekday|workday)s", true, workdays),
    Rule("weekend") { _, today -> Repeating("FREQ=WEEKLY;BYDAY=SA", nextWeekday(today, 5)) },
    // Before days of the month, as “every 15th apr” starts with one of those.
    Rule("(?:year on (?:the )?)?$MONTH_DAY") { (month1, day1, day2, month2), today ->
        nextYearDay(today, monthNumber((month1 ?: month2)!!), (day1 ?: day2)!!.toInt())?.let { Repeating("FREQ=YEARLY", it) }
    },
    // Before single days, as this also starts with a number.
    Rule("$NTH(?! (?:$DAY|weeks?|months?|years?)$END)(?: day)?(?: of (?:the|every|each) month)?") { (day), today -> monthly(1, day!!.toInt(), today) },
    Rule("last day(?: of (?:the|every) month)?") { _, today -> monthly(1, -1, today) },
    Rule("(?:(other|second|third|$NUMBER|\\d{1,5}(?:st|nd|rd|th)?) )?(day|week|month|year)s?(?: on (?:the )?(?:$PLACE ($DAY)|$NTH|(last day)|($DAY(?:$AND$DAY)*)$PART))?") { groups, today ->
        val interval = count(groups[0])
        val unit = groups[1]!!.lowercase()
        val (place, placeDay, nth, last, days) = groups.drop(2)
        when {
            interval < 1 || interval > MOST.getValue(unit) -> null
            place != null -> if (unit == "month") monthlyOn(interval, place, placeDay!!, today) else null
            days != null -> if (unit == "week") weekly(interval, days, today) else null
            nth != null || last != null -> if (unit == "month") monthly(interval, if (last != null) -1 else nth!!.toInt(), today) else null
            unit == "month" -> monthly(interval, dayOf(today), today)
            else -> Repeating(withInterval("FREQ=${mapOf("day" to "DAILY", "week" to "WEEKLY", "year" to "YEARLY")[unit]}", interval), today)
        }
    },
    // Not “every morning and evening”, nor “every night owl”.
    Rule("$PERIOD(?!$AND(?:noon|$PERIOD)$END)(?! (?:owls?|shifts?|bus|train)$END)") { _, today -> Repeating("FREQ=DAILY", today) },
    Rule("(?:(other|second) )?($DAY(?:$AND$DAY)*)$PART") { (other, days), today -> weekly(if (other != null) 2 else 1, days!!, today) },
    Rule("quarter") { _, today -> monthly(3, dayOf(today), today) },
    Rule("on ($LONG(?:$AND$LONG)*)", true) { (days), today -> weekly(1, days!!, today) },
    // Not a “weekly report”, nor “the daily”.
    Rule("(?:once (?:a|per) (day|week|month|year)|(?<=\\S\\s)(?<!the\\s)(daily|weekly|monthly|yearly|annually)$DETAIL)", true) { (unit, word), today ->
        when ((unit ?: word)!!.lowercase()[0]) {
            'm' -> monthly(1, dayOf(today), today)
            'd' -> Repeating("FREQ=DAILY", today)
            'w' -> Repeating("FREQ=WEEKLY", today)
            else -> Repeating("FREQ=YEARLY", today)
        }
    },
)

/** Those that say exactly which day. */
private val WRITTEN = listOf<Pair<String, (Groups, String) -> String?>>(
    "(\\d{4})-(\\d{1,2})-(\\d{1,2})" to { (year, month, day), _ -> makeDate(year!!.toInt(), month!!.toInt(), day!!.toInt()) },
    "(\\d{1,2})([-.])(\\d{1,2})\\2(\\d{4})" to { (day, _, month, year), _ -> makeDate(year!!.toInt(), month!!.toInt(), day!!.toInt()) },
    "$MONTH_DAY(?:,? (\\d{4}))?" to { (month1, day1, day2, month2, year), today ->
        val month = monthNumber((month1 ?: month2)!!)
        val day = (day1 ?: day2)!!.toInt()
        if (year != null) makeDate(year.toInt(), month, day) else nextYearDay(today, month, day)
    },
)

private val DATES = listOf<Pair<String, (Groups, String) -> String?>>(
    // Before what they contain.
    "(?:the )?day after tomorrow" to { _, today -> addDays(today, 2) },
    "(?:next week (?:on )?($DAY)|($DAY) next week)" to { (after, before), today -> addDays(today, 7 - weekday(today) + dayIndex((after ?: before)!!)) },
    "next weekend" to { _, today -> addDays(today, 7 - weekday(today) + 5) },
    "(?:eod|(?:at )?(?:the )?end of (?:(?:the|this) )?day)" to { _, today -> today },
    // The one for work.
    "(?:at )?(?:the )?end of (?:(?:the|this) )?week" to { _, today -> nextWeekday(today, 4) },
    "(?:eom|(?:at )?(?:the )?end of (?:(?:the|this) )?month)" to { _, today -> nextMonthDay(today, -1) },
    "(?:at )?(?:the )?end of next month" to { _, today -> nextMonthDay(addMonths(monthStart(today), 1), -1) },
    "(?:at )?(?:the )?end of (?:(?:the|this) )?year" to { _, today -> "${today.take(4)}-12-31" },
    "(?:today|tonight|this (?:morning|afternoon|evening))" to { _, today -> today },
    "(?:tomorrow|tmrw?)$PART" to { _, today -> addDays(today, 1) },
    "next year" to { _, today -> makeDate(today.take(4).toInt() + 1, 1, 1) },
    "next week" to { _, today -> addDays(today, 7 - weekday(today)) },
    "next month" to { _, today -> addMonths(monthStart(today), 1) },
    "(?:this |the )?weekend" to { _, today -> nextWeekday(today, 5) },
    "next ($DAY)$PART" to { (day), today -> addDays(today, 7 - weekday(today) + dayIndex(day!!)) },
    "in (\\d{1,5}|an?|a couple of|$NUMBER) (day|week|month|year)s?(?:'? time)?" to { (text, unit), today ->
        // Zero counts as one, like “a”.
        val much = count(text).coerceAtLeast(1)
        val name = unit!!.lowercase()
        when {
            much > MOST.getValue(name) -> null
            name == "day" -> addDays(today, much)
            name == "week" -> addDays(today, much * 7)
            name == "year" -> addMonths(today, much * 12)
            else -> addMonths(today, much)
        }
    },
    // A weekday in front of it says nothing new. On its own too, as it can belong to a repeat.
    *WRITTEN.map { (pattern, read) -> ON_DAY + pattern to read }.toTypedArray(),
    *WRITTEN.toTypedArray(),
    // Before single days. Not “sun hats”, “in the sun” and “Black Friday”.
    ("(?:(?:this |coming |this coming )($DAY)|(?<!the\\s)(?<!in\\s)(?<!black\\s)(?<!good\\s)(?:(sun|sat|wed)$DETAIL|(?!(?:sun|sat|wed)$END)($DAY)))$PART") to { days, today ->
        nextWeekday(addDays(today, 1), dayIndex(days.firstNotNullOf { it }))
    },
)

private const val AT = "(?:at |@(?: )?)"
private val TIME = listOf(
    "$AT?(\\d{1,2})(?::(\\d{2}))?\\s?([ap]m|[ap]\\.m\\.)",
    "$AT?(\\d{1,2}):(\\d{2})(?:\\s?(?:hrs?|h))?",
    "(?<!look\\s)(?<!looking\\s)at (\\d{1,2})(?:h|\\s?o'?clock)?",
    "$AT(\\d{1,2})[.h](\\d{2})",
    "at (noon)",
).joinToString("|")

/** Such as “in half an hour”. */
private val SOON = "in (?:(\\d{1,4}|$NUMBER) (?:minute|min)s?|(half an|\\d{1,3}|an|$NUMBER) (?:hour|hr)s?|(\\d{1,3})(?:h|hrs?))"

private fun clock(hour: Int, minute: Int) = "${hour.toString().padStart(2, '0')}:${minute.toString().padStart(2, '0')}"

private fun parseTime(groups: Groups): String? {
    if (groups[8] != null) return "12:00"
    var hour = (groups[0] ?: groups[3] ?: groups[5] ?: groups[6])!!.toInt()
    val minute = (groups[1] ?: groups[4] ?: groups[7])?.toInt() ?: 0
    groups[2]?.let { half ->
        if (hour !in 1..12) return null
        hour = hour % 12 + if (half[0].lowercaseChar() == 'p') 12 else 0
    }
    return if (hour < 24 && minute < 60) clock(hour, minute) else null
}

private val STARTS_WITH_MARKS = Regex("^$PUNCTUATION*")
private val ENDS_WITH_MARK = Regex("$PUNCTUATION\\z")
private val LOOSE_MARKS = Regex("[,;:]+\\z")
private val ENDS = Regex("^$PUNCTUATION*(?:\\s|\\z)")
private val SPACES = Regex("\\s+")
private val WAIT = Regex("(?<!\\S)(?:wait|hide)\\s+(?:until|till)\\s+\\z", RegexOption.IGNORE_CASE)
private val LATE = Regex("(?:to(night)|(night)s?|evenings?|afternoons?)\\z", RegexOption.IGNORE_CASE)
private val BARE_HOUR = Regex("^at\\s+\\d{1,2}(?:\\s?o'?clock)?\\z", RegexOption.IGNORE_CASE)
private val ROUGH = Regex("^(?:once\\s+)?$ROUGHLY|^(?:once\\s+)?\\S+\\s+(?:~|$ROUGHLY)|\\sso\\z", RegexOption.IGNORE_CASE)

/** What is left without some pieces, in order. Doesn't leave a comma on its own. */
private fun without(text: String, pieces: List<Pair<Match, String?>>): String {
    var rest = ""
    var from = 0
    for ((piece, instead) in pieces) {
        rest += text.substring(from, piece.start) + instead.orEmpty()
        from = piece.end
        if (instead != null) continue
        val mark = STARTS_WITH_MARKS.find(text.substring(piece.end))!!.value
        if (mark.isEmpty()) continue
        rest = rest.trimEnd()
        if (rest.isEmpty() || ENDS_WITH_MARK.containsMatchIn(rest)) from += mark.length
    }
    val end = text.substring(from)
    return if (pieces.isNotEmpty() && end.isBlank()) rest.trimEnd().replace(LOOSE_MARKS, "") else rest + end
}

/** These are used again for every letter that is typed. */
private val patterns = java.util.concurrent.ConcurrentHashMap<String, Regex>()
private fun regexOf(pattern: String) = patterns.getOrPut(pattern) {
    Regex("(?<!\\S)(?:${pattern.replace(" ", "\\s+")})(?=$PUNCTUATION*(?:\\s|\\z))", RegexOption.IGNORE_CASE)
}

private class Found(val groups: Groups, val start: Int, val end: Int)

/** Find whole words matching a pattern. */
private fun find(text: String, pattern: String): List<Found> =
    regexOf(pattern).findAll(text).map { match -> Found(match.groups.drop(1).map { it?.value }, match.range.first, match.range.last + 1) }.toList()

private class Parser(val text: String, val context: Context) {
    val matches = mutableListOf<Match>()

    /** What had a meaning but was followed by another of its kind. Parts of it have none. */
    val passed = mutableListOf<Span>()

    /** Also not a part of it, so “friday” doesn't take over from “every friday”. */
    fun dismissed(start: Int, end: Int) = context.ignored.any { start >= it.start && end <= it.end }

    /** Claim a piece of text, unless it is taken or the user said to ignore it. */
    fun claim(kind: Kind, start: Int, end: Int): Boolean {
        if (dismissed(start, end) || matches.any { start < it.end && end > it.start }) return false
        return matches.add(Match(kind, start, end, text.substring(start, end)))
    }

    /**
     * Claim the last text that means something, as people correct themselves by
     * typing on. Where patterns overlap, the first one is right.
     */
    fun <T : Any> last(kind: Kind, patterns: List<Pair<String, (Groups, String) -> T?>>): T? {
        val found = mutableListOf<Pair<Span, T>>()
        for ((pattern, read) in patterns) for (match in find(text, pattern)) {
            val (start, end) = match.start to match.end
            if (dismissed(start, end) || matches.any { start < it.end && end > it.start } || passed.any { it.overlaps(start, end) } || found.any { it.first.overlaps(start, end) }) continue
            read(match.groups, text.substring(start, end))?.let { found += Span(start, end) to it }
        }
        val best = found.maxByOrNull { it.first.start } ?: return null
        claim(kind, best.first.start, best.first.end)
        passed += found.map { it.first }
        return best.second
    }

    /** Find the last name after a symbol. Names may contain spaces, the longest wins. */
    fun <T> named(kind: Kind, symbol: Char, options: List<T>, names: (T) -> List<String>): T? {
        val candidates = options.flatMap { option -> names(option).map { it to option } }.filter { it.first.isNotEmpty() }.sortedByDescending { it.first.length }
        if (candidates.isEmpty()) return null
        for (at in text.indices.reversed()) {
            if (text[at] != symbol || (at > 0 && !text[at - 1].isWhitespace())) continue
            // Not in lower case first, as some letters are two then.
            val found = candidates.find { (name) -> text.startsWith(name, at + 1, ignoreCase = true) && ENDS.containsMatchIn(text.substring(at + 1 + name.length)) } ?: continue
            if (claim(kind, at, at + 1 + found.first.length)) return found.second
        }
        return null
    }
}

private class Mention(val match: Match, val at: Int, val task: Task)

private val OFTEN = Regex("^\\s*(?:daily|weekly|monthly|yearly|annually)\\b", RegexOption.IGNORE_CASE)

/** When there is no name in front of it, where “weekly” can only be a repeat. */
fun parseDate(text: String, context: Context) = parse(if (OFTEN.containsMatchIn(text)) "- $text" else text, context)

/** Whether the name can start with this, without reading it. Markdown and links come first. */
private fun Task.startsLike(letter: Char) = content.firstOrNull { !it.isWhitespace() }?.let { it.lowercaseChar() == letter || !it.isLetterOrDigit() } == true

fun parse(text: String, context: Context): Parsed = with(Parser(text, context)) {
    val today = context.today
    fun dates(before: String, accept: (String) -> Boolean = { true }) = DATES.map { (pattern, resolve) ->
        // The one with a reference to a group doesn't have others before it.
        "$before$pattern" to { groups: Groups, _: String -> resolve(groups, today)?.takeIf(accept) }
    }

    // First, as the name of a task can have anything in it.
    val mentions = mutableListOf<Mention>()
    if ('&' in text) {
        fun named(tasks: List<Task>) = tasks.map { it.typedName to it }.filter { it.first.isNotEmpty() }
        val known = named(context.refs)
        val tasks = context.tasks()
        for (at in text.indices) {
            if (text[at] != '&' || (at > 0 && !text[at - 1].isWhitespace())) continue
            val isNext = { (name, _): Pair<String, Task> -> text.startsWith(name, at + 1, ignoreCase = true) && ENDS.containsMatchIn(text.substring(at + 1 + name.length)) }
            val old = known.find(isNext)
            // The longest one, if possible in this project. There can be many, so first by what they start with.
            val first = text.getOrNull(at + 1)?.lowercaseChar()
            val other = if (first == null) null else named(tasks.filter { it.startsLike(first) }).filter(isNext)
                .minWithOrNull(compareBy({ -it.first.length }, { it.second.projectId != context.projectId }))
            val (name, task) = (if (old != null && (other == null || other.first.length <= old.first.length)) old else other) ?: continue
            val end = at + 1 + name.length
            val wait = if (task !== old?.second && context.waiting && context.canWait(task.id)) WAIT.find(text.substring(0, at)) else null
            if (if (wait != null) claim(Kind.Wait, wait.range.first, end) else claim(Kind.Task, at, end)) mentions += Mention(matches.last(), at, task)
        }
    }

    // Before other dates, which it contains.
    val waits = dates("(?:wait|hide) (?:until|till) (?:on )?") { it > today }
    var waitUntil: String? = null
    if (context.waiting) waitUntil = last(Kind.Wait, waits)
    // Then it's just text, rather than a date to do it on.
    else for ((pattern, read) in waits) passed += find(text, pattern).filter { read(it.groups, "") != null }.map { Span(it.start, it.end) }

    val repeat = last(Kind.Repeat, REPEATS.map { rule ->
        // The first group is for “every!”.
        val pattern = if (rule.instead) "(\\b\\B)?${rule.pattern}" else "(?:once )?(?:$ROUGHLY )?(?:every|each)(!)? (?:~(?: )?|$ROUGHLY )?${rule.pattern}(?: or so)?"
        pattern to { groups: Groups, found: String ->
            rule.read(groups.drop(1), today)?.let { result ->
                val flexible = if (context.flexible && ROUGH.containsMatchIn(found)) flexibleRule(result.rule) else null
                Repeating(flexible ?: (result.rule + if (groups[0] != null) ";FROM=DONE" else ""), result.start)
            }
        }
    })
    var recurrence = repeat?.rule
    var until: String? = null
    matches.find { it.kind == Kind.Repeat }?.let { repeated ->
        // Only after what it's about, unlike “open until friday every week”.
        val before = Span(0, repeated.end)
        passed += before
        until = last(Kind.Repeat, dates("(?<!wait\\s)(?<!hide\\s)(?:until|till|ending|ends) (?:on )?"))
        passed -= before
    }
    // Not “the 15th floor”.
    val onDay = "(?<!week\\s)(?<!weeks\\s)(?:due|(?:due )?(?:on|by|from|starting)) (?:the )?$NTH$DETAIL" to { (day): Groups, _: String -> monthly(1, day!!.toInt(), today)?.start }
    var dueDate = last(Kind.Date, dates("(?:(?:due )?(?:(?:on|by|from|starting) )?)") + onDay) ?: repeat?.start
    val day = matches.find { it.kind == Kind.Date }
    val repeats = matches.find { it.kind == Kind.Repeat }
    // “Every month from feb 1” is on the 1st, not on the day that it is now.
    if (day != null && repeats != null && recurrence != null && !OWN_DAY.containsMatchIn(repeats.text)) {
        recurrence = recurrence.replace(Regex("BYMONTHDAY=\\d+"), "BYMONTHDAY=${dayOf(dueDate!!)}")
    }
    if (recurrence != null && until != null) recurrence = withEnd(recurrence, until)
    var dueTime = last(Kind.Time, listOf(TIME to { groups: Groups, _: String -> parseTime(groups) }))
    if (day != null && dueTime == null) {
        // Only right after a date, unlike “High Noon”.
        val noon = find(text, "noon").find {
            val between = if (it.start > day.start) text.substring(minOf(day.end, it.start), it.start) else text.substring(it.end, maxOf(it.end, day.start))
            between.isBlank() && !dismissed(it.start, it.end)
        }
        if (noon != null && claim(Kind.Time, noon.start, noon.end)) dueTime = "12:00"
    }
    val typedTime = matches.find { it.kind == Kind.Time }?.text ?: ""
    // “Tonight at 8” is not in the morning.
    val late = LATE.find((day ?: repeats)?.text ?: "")
    if (late != null && dueTime != null) {
        val hour = dueTime.take(2).toInt()
        val exact = typedTime.contains('m', ignoreCase = true)
        if (!exact && hour > (if (late.groups[2] != null) 4 else 0) && hour < 12) dueTime = "${hour + 12}${dueTime.drop(2)}"
    }
    // “At 5” in the afternoon isn't early in the morning, that has passed.
    val now = context.now
    if (now != null && dueTime != null && recurrence == null && dueDate == today && dueTime <= now && BARE_HOUR.containsMatchIn(typedTime)) {
        val later = "${dueTime.take(2).toInt() + 12}${dueTime.drop(2)}"
        if (later > now && later < "24") dueTime = later
    }
    if (now != null && dueDate == null && dueTime == null) {
        last(Kind.Date, listOf(SOON to { (minutes, long, short): Groups, _: String ->
            val hours = long ?: short
            val more = if (minutes != null) count(minutes) else if (hours!!.startsWith("half", ignoreCase = true)) 30 else count(hours) * 60
            val total = now.take(2).toInt() * 60 + now.substring(3, 5).toInt() + more
            addDays(today, total / 1440) to clock(total / 60 % 24, total % 60)
        }))?.let { (date, time) ->
            dueDate = date
            dueTime = time
        }
    }
    if (dueTime != null && dueDate == null) dueDate = if (now != null && dueTime!! <= now) addDays(today, 1) else today

    val priority = last(Kind.Priority, listOf("(?<!the\\s)p([1-4])(?! (?:of|bus|parking|garage|car park|level|visa|form)$END)" to { (level): Groups, _: String -> level!!.toInt() }))
    val labels = mutableListOf<String>()
    for (found in find(text, "@([^\\s@]*[^\\s@,.;:!?])")) {
        val label = found.groups[0]!!
        if (label.codePointCount(0, label.length) <= 60 && claim(Kind.Label, found.start, found.end) && label !in labels) labels += label
    }

    val projectId = named(Kind.Project, '#', context.projects) { listOf(it.name) }?.id
    val where = projectId ?: context.projectId
    var sectionId: String? = null
    var assigneeId: String? = null
    if (where != null) {
        sectionId = named(Kind.Section, '/', context.sections.filter { it.projectId == where }) { listOf(it.name) }?.id
        assigneeId = named(Kind.Person, '+', context.people(where)) { listOf(it.name, it.name.substringBefore(' '), it.email) }?.id
    }
    // Only for the last one. Others are just mentioned.
    val awaited = mentions.findLast { it.match.kind == Kind.Wait }
    val mentioned = mentions.filter { it !== awaited }
    for (mention in mentioned) matches[matches.indexOf(mention.match)] = Match(Kind.Task, mention.at, mention.match.end, text.substring(mention.at, mention.match.end))
    val link = context.link
    val ordered = matches.sortedBy { it.start }
    // Without the symbol, the name of another task is just text.
    Parsed(without(text, ordered.map { match -> if (match.kind != Kind.Task) match to null else if (link == null) match.copy(end = match.start + 1) to null else match to link(mentioned.first { it.at == match.start }.task) }).replace(SPACES, " ").trim(), dueDate, dueTime, recurrence, waitUntil, priority, projectId, sectionId, assigneeId, labels, ordered, awaited?.task?.id, mentioned.map { it.task }.distinctBy { it.id })
}

/** Everything in a text that would be recognized, to leave it alone. */
fun recognized(text: String, context: Context): List<Span> {
    val ignored = mutableListOf<Span>()
    // Ignoring one can make way for another.
    while (true) {
        // Links to other tasks stay what they are.
        val matches = parse(text, context.copy(ignored = ignored.toList())).matches.filter { match -> match.kind != Kind.Task || context.refs.none { "&${it.typedName}" == match.text } }
        if (matches.isEmpty()) return ignored
        ignored += matches.map { Span(it.start, it.end, fixed = true) }
    }
}

/** Keep ignoring the same words after an edit, which left the cursor somewhere. */
fun moveIgnored(ignored: List<Span>, before: String, after: String, caret: Int): List<Span> {
    // What was replaced. The cursor tells which one of two equal words it was.
    val most = minOf(before.length, after.length - caret)
    var same = 0
    while (same < most && before[before.length - 1 - same] == after[after.length - 1 - same]) same++
    val to = before.length - same
    var from = 0
    while (from < minOf(to, after.length - same) && before[from] == after[from]) from++
    val typed = after.substring(from, after.length - same)
    val shift = after.length - before.length
    return ignored.mapNotNull { span ->
        when {
            // Typing on at the end of a word.
            span.end == from && to == from -> span.copy(end = span.end + typed.takeWhile { !it.isWhitespace() }.length)
            span.end <= from -> span
            span.start >= to -> span.copy(start = span.start + shift, end = span.end + shift)
            // Changing a part of it, such as fixing a typo.
            span.start <= from && to <= span.end && to - from < span.end - span.start -> span.copy(end = span.end + shift)
            else -> null
        }
    }
}

/** The schedule of an existing task after typing something. */
fun reschedule(current: Schedule, parsed: Parsed, today: String): Schedule {
    val typed = parsed.matches.map { it.kind }.toSet()
    var date = if (Kind.Date in typed || Kind.Repeat in typed || Kind.Time in typed) parsed.dueDate else current.dueDate
    // A time says nothing about the date, and neither does something like "every
    // day", as opposed to "every Friday".
    // “Every month” is on the day of the date, as opposed to “every 15th”.
    val repeat = parsed.matches.find { it.kind == Kind.Repeat }?.text.orEmpty()
    val monthly = Regex("FREQ=MONTHLY.*BYMONTHDAY=\\d").containsMatchIn(parsed.recurrence.orEmpty()) && !OWN_DAY.containsMatchIn(repeat)
    // “Every 5 jan” has a date too, as opposed to “every 2 years”.
    val yearly = parsed.recurrence == "FREQ=YEARLY" && repeat.any { it.isDigit() } && !Regex("year|annual", RegexOption.IGNORE_CASE).containsMatchIn(repeat)
    val vague = Kind.Date !in typed && (Kind.Repeat !in typed || monthly || (!yearly && "BY" !in parsed.recurrence!!))
    var recurrence = parsed.recurrence ?: current.recurrence
    if (vague && current.dueDate != null && (Kind.Repeat !in typed || current.dueDate >= today)) {
        date = current.dueDate
        if (monthly) recurrence = recurrence!!.replace(Regex("BYMONTHDAY=\\d+"), "BYMONTHDAY=${date.substring(8).toInt()}")
    }
    return Schedule(date, parsed.dueTime ?: current.dueTime, recurrence)
}
