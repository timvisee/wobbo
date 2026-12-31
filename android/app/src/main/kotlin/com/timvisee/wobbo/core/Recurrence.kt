// Predicts the next occurrence of a recurring task, so that completing one works
// offline. Has to match src/recurrence.rs, which is tested with the same cases.

package com.timvisee.wobbo.core

import java.time.LocalDate

/** Dates are compared as text, so there is none after the year 9999. */
fun nextOccurrence(rule: String, due: String, today: String): String? =
    findNext(rule, due.toDate(), today.toDate())?.takeIf { it.year <= 9999 }?.toString()?.takeIf { it <= (endOf(rule) ?: it) }

private val UNTIL = Regex(";UNTIL=(\\d{4})(\\d\\d)(\\d\\d)")

/** The last day that it can be due. */
fun endOf(rule: String): String? = UNTIL.find(rule)?.groupValues?.drop(1)?.joinToString("-")
fun withEnd(rule: String, end: String?) = rule.replace(UNTIL, "") + if (end != null) ";UNTIL=${end.replace("-", "")}" else ""

/**
 * The rule to go on with. It remembers the day when the next month is too short
 * for it, as it would stay on that earlier day otherwise.
 */
fun ruleAfter(rule: String, due: String, next: String): String {
    val fixed = Regex("FREQ=(MONTHLY|YEARLY)").containsMatchIn(rule) && !Regex("BYMONTHDAY|BYDAY|FROM=DONE|FLEX").containsMatchIn(rule)
    return if (fixed && dayOf(next) < dayOf(due)) "$rule;BYMONTHDAY=${dayOf(due)}" else rule
}

private fun findNext(rule: String, due: LocalDate, today: LocalDate): LocalDate? {
    val parts = ruleParts(rule)
    val freq = parts["FREQ"]
    val interval = parts["INTERVAL"]?.toLong() ?: 1
    if ("FLEX" in parts) {
        val next = when (freq) {
            "MONTHLY" -> today.plusMonths(interval)
            "YEARLY" -> today.plusMonths(interval * 12)
            "WEEKLY" -> today.plusWeeks(interval)
            else -> today.plusDays(interval)
        }
        // Never the same day, which would look like the same occurrence.
        return if (next == due) next.plusDays(1) else next
    }
    val base = if (parts["FROM"] == "DONE") today else due
    val after = if (due > today) due else today
    val behind = maxOf(0, after.toEpochDay() - base.toEpochDay())
    val every = { days: Long -> base.plusDays((behind / days + 1) * days) }
    if (freq == "DAILY") return every(interval)
    val byDay = parts["BYDAY"]
    if (freq == "WEEKLY") {
        if (byDay == null) return every(interval * 7)
        val days = byDay.split(',').map { DAY_CODES.indexOf(it) }
        val monday = base.minusDays(base.dayOfWeek.value - 1L)
        for (n in 1..(interval + 1) * 7) {
            val date = after.plusDays(n)
            val week = (date.toEpochDay() - monday.toEpochDay()) / 7
            if (date.dayOfWeek.value - 1 in days && week % interval == 0L) return date
        }
        return null
    }

    val step = interval * if (freq == "YEARLY") 12 else 1
    val day = parts["BYMONTHDAY"]?.toInt() ?: base.dayOfMonth
    var month = base.withDayOfMonth(1)
    while (month.year <= 9999) {
        val last = month.lengthOfMonth()
        val date = if (byDay != null) nthWeekday(month.toString(), byDay.dropLast(2).toInt(), DAY_CODES.indexOf(byDay.takeLast(2))).toDate()
        else month.withDayOfMonth(if (day == -1) last else minOf(day, last))
        if (date > after) return date
        month = month.plusMonths(step)
    }
    return null
}
