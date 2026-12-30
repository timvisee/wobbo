// Counting completed tasks per day, week or month, see `web/src/lib/stats.ts`.

package com.timvisee.wobbo.core

enum class Period(val title: String, val count: Int) { Day("30 days", 30), Week("12 weeks", 12), Month("12 months", 12) }

fun startOfWeek(date: String, weekStart: Int) = addDays(date, -((weekday(date) - weekStart + 7) % 7))

fun startOf(date: String, period: Period, weekStart: Int): String = when (period) {
    Period.Day -> date
    Period.Week -> startOfWeek(date, weekStart)
    Period.Month -> monthStart(date)
}

/** The start of the last periods, up to the one that has today in it. */
fun periods(today: String, period: Period, weekStart: Int): List<String> {
    val last = startOf(today, period, weekStart)
    return (1 - period.count..0).map {
        when (period) {
            Period.Day -> addDays(last, it)
            Period.Week -> addDays(last, it * 7)
            Period.Month -> addMonths(last, it)
        }
    }
}

/** Days in a row with something completed. Today doesn't break it yet. */
fun streak(days: Set<String>, today: String): Int =
    generateSequence(if (today in days) today else addDays(today, -1)) { addDays(it, -1) }.takeWhile { it in days }.count()

fun longestStreak(days: Set<String>): Int =
    days.filter { addDays(it, -1) !in days }.maxOfOrNull { start -> generateSequence(start) { addDays(it, 1) }.takeWhile { it in days }.count() } ?: 0

/** The day of the week with the most, from 0 for Monday. Null while that says little. */
fun busiestWeekday(counts: Map<String, Int>): Int? {
    val sums = IntArray(7)
    for ((day, count) in counts) sums[weekday(day)] += count
    val most = sums.max()
    // It has to stand out from an even spread.
    if (sums.sum() < 30 || most < sums.sum() / 7.0 * 1.2 || sums.count { it == most } > 1) return null
    return sums.indexOf(most)
}
