// Dates are handled as `YYYY-MM-DD` text, see `web/src/lib/dates.ts`.

package com.timvisee.wobbo.core

import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.abs

val DAY_CODES = listOf("MO", "TU", "WE", "TH", "FR", "SA", "SU")
val DAY_NAMES = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")

/** How to write dates and times. Android sets these, as it knows what is usual where. */
object Formatting {
    /** The order of names, with accents next to their letter. Numbers in them count as such. */
    var names: Comparator<String> = simpleOrder

    /** The app is in English, so dates are too. */
    var locale: Locale = Locale.getDefault().takeIf { it.language == "en" } ?: Locale.UK

    /** Turns the parts of a date, such as `dMMM`, into a pattern. */
    var pattern: (String) -> String = { parts ->
        when (parts) {
            "dMMM" -> "d MMM"
            "dMMMy" -> "d MMM y"
            "MMM" -> "MMM"
            "MMMMy" -> "MMMM y"
            "EEEE" -> "EEEE"
            "EEEdMMM" -> "EEE d MMM"
            "EEEEdMMM" -> "EEEE d MMM"
            "EEEEdMMMy" -> "EEEE d MMM y"
            "EEEEdMMMM" -> "EEEE d MMMM"
            "EEEEdMMMMy" -> "EEEE d MMMM y"
            else -> parts
        }
    }

    /** What the device prefers. */
    var device12: Boolean = false

    /** What the user prefers, or nothing to follow the device. */
    var hour12: Boolean? = null

    private val formatters = HashMap<String, DateTimeFormatter>()

    @Synchronized
    fun formatter(parts: String): DateTimeFormatter = formatters.getOrPut("$locale $parts") { DateTimeFormatter.ofPattern(pattern(parts), locale) }
}

fun String.toDate(): LocalDate = LocalDate.parse(this)
fun localDate(at: Long = System.currentTimeMillis()): String = Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()).toLocalDate().toString()
fun localTime(at: Long = System.currentTimeMillis()): String =
    Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()).toLocalTime().let { "%02d:%02d".format(Locale.ROOT, it.hour, it.minute) }

/** Build a date, or null if there is no such day. */
fun makeDate(year: Int, month: Int, day: Int): String? =
    if (year !in 0..9999) null else runCatching { LocalDate.of(year, month, day).toString() }.getOrNull()

fun addDays(date: String, days: Int): String = date.toDate().plusDays(days.toLong()).toString()

/** Add months, clamping to the end of shorter months. */
fun addMonths(date: String, months: Int): String = date.toDate().plusMonths(months.toLong()).toString()
fun daysInMonth(date: String): Int = date.toDate().lengthOfMonth()
fun daysBetween(a: String, b: String): Int = ChronoUnit.DAYS.between(a.toDate(), b.toDate()).toInt()

/** 0 for Monday up to 6 for Sunday. */
fun weekday(date: String): Int = date.toDate().dayOfWeek.value - 1
fun dayOf(date: String): Int = date.substring(8).toInt()
fun monthStart(date: String): String = "${date.take(8)}01"

fun format(date: String, parts: String): String = Formatting.formatter(parts).format(date.toDate())

/** Short and relative where that is clearer: Today, Friday, 5 Jan. */
fun formatDate(date: String, today: String): String = when (val days = daysBetween(today, date)) {
    0 -> "Today"
    1 -> "Tomorrow"
    -1 -> "Yesterday"
    in 2..6 -> DAY_NAMES[weekday(date)]
    else -> format(date, if (days != 0 && date.take(4) == today.take(4)) "dMMM" else "dMMMy")
}

fun formatPastDay(date: String, today: String): String =
    if (abs(daysBetween(date, today)) < 2) formatDate(date, today)
    else format(date, if (date.take(4) == today.take(4)) "EEEEdMMM" else "EEEEdMMMy")

/** Within a sentence: today, Friday, 5 Jan. */
/** How long a demo stays. Rounded down, so that it never promises too much. */
fun timeLeft(until: Long, now: Long): String {
    val minutes = (until - now) / 60_000
    return when {
        minutes >= 72 * 60 -> plural((minutes / (24 * 60)).toInt(), "day")
        minutes >= 60 -> plural((minutes / 60).toInt(), "hour")
        minutes >= 1 -> plural(minutes.toInt(), "minute")
        else -> "less than a minute"
    }
}

fun inText(date: String, today: String): String =
    formatDate(date, today).let { if (it in listOf("Today", "Tomorrow", "Yesterday")) it.lowercase() else it }

fun formatTime(time: String, hour12: Boolean = Formatting.hour12 ?: Formatting.device12): String {
    val (hour, minute) = time.split(':').map { it.toInt() }
    return LocalTime.of(hour, minute).format(DateTimeFormatter.ofPattern(if (hour12) "h:mm a" else "HH:mm", Formatting.locale))
}

fun formatSchedule(schedule: Schedule, today: String): String {
    val date = formatDate(schedule.dueDate ?: return "", today)
    return schedule.dueTime?.let { "$date ${formatTime(it)}" } ?: date
}

fun formatMoment(at: Long): String = "${format(localDate(at), "dMMMy")}, ${formatTime(localTime(at))}"

fun ordinal(n: Int): String = "$n" + if (n % 100 in 11..13) "th" else when (n % 10) { 1 -> "st"; 2 -> "nd"; 3 -> "rd"; else -> "th" }

val NTH_NAMES = mapOf(1 to "first", 2 to "second", 3 to "third", 4 to "fourth", -1 to "last")

/** Such as the second monday in the month of a date, or the last with -1. */
fun nthWeekday(date: String, nth: Int, day: Int): String {
    val first = monthStart(date)
    val start = addDays(first, (day - weekday(first) + 7) % 7)
    if (nth > 0) return addDays(start, (nth - 1) * 7)
    return addDays(start, (daysInMonth(first) - dayOf(start)) / 7 * 7)
}

fun ruleParts(rule: String): Map<String, String> =
    rule.split(';').filter { '=' in it }.associate { it.substringBefore('=') to it.substringAfter('=') }

private val NTH_DAY = Regex("""^(-?\d)(\w\w)$""")

/** Describe a recurrence rule, in words that quick add understands too. */
fun describeRule(rule: String): String {
    val end = endOf(rule) ?: return describeRepeat(rule)
    return "${describeRepeat(withEnd(rule, null))} until ${format(end, "dMMMy")}"
}

private fun describeRepeat(rule: String): String {
    val parts = ruleParts(rule)
    val interval = parts["INTERVAL"]?.toInt() ?: 1
    val every = if ("FLEX" in parts) "about every" else if (parts["FROM"] == "DONE") "every!" else "every"
    val unit = mapOf("DAILY" to "day", "WEEKLY" to "week", "MONTHLY" to "month", "YEARLY" to "year")[parts["FREQ"]]
    val period = if (interval == 1) "$every $unit" else "$every $interval ${unit}s"
    val byDay = parts["BYDAY"]
    if (byDay == "MO,TU,WE,TH,FR" && interval == 1) return "$every weekday"
    if (byDay != null) {
        NTH_DAY.find(byDay)?.let {
            val day = "${NTH_NAMES[it.groupValues[1].toInt()]} ${DAY_NAMES[DAY_CODES.indexOf(it.groupValues[2])]}"
            return if (interval == 1) "$every $day of the month" else "$period on the $day"
        }
        val days = byDay.split(',').joinToString(", ") { DAY_NAMES[DAY_CODES.indexOf(it)].take(3) }
        return if (interval == 1) "$every $days" else "$period on $days"
    }
    val monthDay = parts["BYMONTHDAY"]
    if (monthDay != null && parts["FREQ"] == "MONTHLY") return "$period on the ${if (monthDay == "-1") "last day" else ordinal(monthDay.toInt())}"
    return period
}
