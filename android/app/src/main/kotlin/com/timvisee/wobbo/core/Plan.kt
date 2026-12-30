// Planning a day: which tasks to go through, how much fits, and in what order.
// See `web/src/lib/plan.ts`.

package com.timvisee.wobbo.core

import kotlin.math.roundToInt

enum class Reason { Overdue, Today, Good, Soon, Important;
    val isSuggestion get() = this >= Good
}

data class ToPlan(val task: Task, val reason: Reason)

/** How many tasks to suggest, besides those that are due. */
const val SUGGESTIONS = 5
private const val SOON_DAYS = 3

/** The open tasks to go through, in order. */
fun toPlan(tasks: List<Task>, today: String, me: String, owned: Set<String>): List<ToPlan> {
    val until = addDays(today, SOON_DAYS)
    fun reason(task: Task): Reason? {
        val due = task.dueDate
        return when {
            task.isFlexible -> if (isGoodTime(task, today)) Reason.Good else null
            due == null -> if (task.priority <= 2) Reason.Important else null
            due < today -> Reason.Overdue
            due == today -> Reason.Today
            // What repeats comes back by itself, no need to get ahead with it.
            due <= until && task.recurrence == null -> Reason.Soon
            else -> null
        }
    }
    return tasks
        .filter { if (it.assigneeId != null) it.assigneeId == me else it.projectId in owned }
        .mapNotNull { task -> reason(task)?.let { ToPlan(task, it) } }
        .sortedWith(compareBy({ it.reason }, { "${it.task.dueDate} ${it.task.dueTime ?: "99"}" }, { it.task.priority }, { it.task.position }))
}

/** Whether there is enough to plan to bring it up. */
fun worthPlanning(items: List<ToPlan>) = items.any { it.reason == Reason.Overdue } || items.count { it.reason == Reason.Today } >= 3

private fun median(numbers: List<Int>): Double {
    val sorted = numbers.sorted()
    val half = sorted.size / 2
    return if (sorted.size % 2 == 1) sorted[half].toDouble() else (sorted[half - 1] + sorted[half]) / 2.0
}

data class Pace(val count: Int, /** Such as "on a Friday". */ val period: String)

/** What someone usually completes on a day like today, given the days of all they completed. */
fun usualPace(completed: List<String>, today: String): Pace? {
    val counts = completed.filter { it != today }.groupingBy { it }.eachCount()
    val first = counts.keys.minOrNull() ?: return null
    if (first > addDays(today, -14)) return null
    val same = (1..8).map { addDays(today, -7 * it) }.filter { it >= first }
    val usual = if (same.size >= 4) median(same.map { counts[it] ?: 0 }).roundToInt() else 0
    if (usual > 0) return Pace(usual, "on a ${DAY_NAMES[weekday(today)]}")
    val active = (1..28).map { counts[addDays(today, -it)] ?: 0 }.filter { it > 0 }
    return if (active.size >= 5) Pace(median(active).roundToInt(), "a day") else null
}

data class Fullness(val text: String, val over: Boolean)

/** How full the day is, in words. This is a hint, so it stays friendly. */
fun describeDay(planned: Int, done: Int, pace: Pace?): Fullness {
    val amount = listOfNotNull("$done done".takeIf { done > 0 }, "$planned planned".takeIf { planned > 0 }).joinToString(", ").ifEmpty { "Nothing planned yet" }
    return when {
        pace == null -> Fullness(amount, false)
        planned + done <= pace.count -> Fullness("$amount. You usually finish about ${pace.count} ${pace.period}.", false)
        planned == 0 -> Fullness("$amount, more than usual.", false)
        else -> Fullness("$amount, and you usually finish about ${pace.count} ${pace.period}. Maybe something can wait.", true)
    }
}

/**
 * Put the tasks of a day in the chosen order, with new ones at the end. Those
 * with a time always follow the clock, in the places that such tasks have.
 */
fun arrange(tasks: List<Task>, ids: List<String>): List<Task> {
    val places = ids.withIndex().associate { (i, id) -> id to i }
    val ordered = tasks.sortedBy { places[it.id] ?: ids.size }
    val timed = ArrayDeque(ordered.filter { it.dueTime != null }.sortedBy { it.dueTime })
    return ordered.map { if (it.dueTime != null) timed.removeFirst() else it }
}
