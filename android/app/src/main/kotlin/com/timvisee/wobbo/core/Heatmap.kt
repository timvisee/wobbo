// A year of days as a grid of weeks, colored by how much happened. See `web/src/lib/heatmap.ts`.

package com.timvisee.wobbo.core

/** From which count each level starts. One very busy day doesn't make all others look empty. */
fun thresholds(counts: List<Int>): List<Int> {
    val busy = counts.filter { it > 0 }.sorted()
    if (busy.isEmpty()) return listOf(1, 2, 3, 4)
    val steps = mutableListOf(1)
    for (part in listOf(0.25, 0.5, 0.75)) steps += maxOf(busy[(busy.size * part).toInt().coerceAtMost(busy.lastIndex)], steps.last() + 1)
    return steps
}

fun levelOf(count: Int, steps: List<Int>): Int = steps.count { count >= it }

/** Without days that are still to come. [month] is there for the first week that starts in it. */
data class Week(val days: List<String>, val month: String)

/** The last weeks, up to today. */
fun weeksUntil(today: String, weekStart: Int, count: Int = 53): List<Week> {
    val first = addDays(startOfWeek(today, weekStart), -7 * (count - 1))
    var last = ""
    return List(count) { i ->
        val days = List(7) { addDays(first, i * 7 + it) }.filter { it <= today }
        val month = days[0].take(7)
        val isNew = month != last
        last = month
        // One at the very start may be cut off by the next.
        val fits = i > 0 || addDays(days[0], 14).take(7) == month
        Week(days, if (isNew && fits) format(days[0], "MMM") else "")
    }
}
