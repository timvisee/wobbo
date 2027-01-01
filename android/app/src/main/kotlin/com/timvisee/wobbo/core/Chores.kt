// Repeating roughly every so often, and taking turns. See `web/src/lib/chores.ts`.

package com.timvisee.wobbo.core

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private val LENGTH = mapOf("DAILY" to 1, "WEEKLY" to 7, "MONTHLY" to 30, "YEARLY" to 365)

fun isFlexible(rule: String?): Boolean = rule != null && "FLEX=1" in rule.split(';')
val Task.isFlexible get() = isFlexible(recurrence)

/** Turn a rule into one that is flexible, or not when that makes no sense. */
fun flexibleRule(rule: String): String? {
    if (rule.split(';').any { it.startsWith("BYDAY=") && ',' in it }) return null
    return (rule.split(';').filter { it.startsWith("FREQ=") || it.startsWith("INTERVAL=") } + "FLEX=1" + rule.split(';').filter { it.startsWith("UNTIL=") }).joinToString(";")
}

fun strictRule(rule: String) = rule.replace(";FLEX=1", "")

/** Days between two times, and how many of those it may be early or late. */
fun rhythm(rule: String): Pair<Int, Int> {
    val parts = ruleParts(rule)
    val days = (LENGTH[parts["FREQ"]] ?: 1) * (parts["INTERVAL"]?.toInt() ?: 1)
    return days to max(1, (days / 4.0).roundToInt())
}

enum class Phase { Early, Good, Late }

/** [level] is how far along it is, 1 when it's as late as it should get. */
data class Ripeness(val phase: Phase, val level: Float)

fun ripeness(task: Schedule, today: String): Ripeness? {
    val due = task.dueDate ?: return null
    val rule = task.recurrence?.takeIf(::isFlexible) ?: return null
    val (days, slack) = rhythm(rule)
    val past = daysBetween(due, today)
    // Never on the day it was done, for what comes back every day.
    val phase = if (past < -min(slack, days - 1)) Phase.Early else if (past <= slack) Phase.Good else Phase.Late
    return Ripeness(phase, min(1f, max(0f, (days + past).toFloat() / (days + slack))))
}

/** Whether a task had to be done before today. Flexible ones never do. */
fun isOverdue(task: Task, today: String) = task.dueDate != null && task.dueDate < today && !task.isFlexible
fun isGoodTime(task: Task, today: String) = ripeness(task.schedule, today)?.let { it.phase != Phase.Early } ?: false

fun byRipeness(today: String): Comparator<Task> =
    compareByDescending<Task> { ripeness(it.schedule, today)?.level ?: 0f }.thenBy { it.dueDate }

fun agoInDays(date: String, today: String): String {
    val days = daysBetween(date, today)
    return when {
        days <= 0 -> "today"
        days == 1 -> "yesterday"
        days < 21 -> "$days days ago"
        days < 60 -> "${(days / 7.0).roundToInt()} weeks ago"
        days < 700 -> "${(days / 30.4).roundToInt()} months ago"
        else -> "${(days / 365.0).roundToInt()} years ago"
    }
}

fun describeRipeness(task: Task, today: String, short: Boolean = false): String {
    val phase = ripeness(task.schedule, today)?.phase
    val last = task.lastDoneAt?.let { "last done ${agoInDays(localDate(it), today)}" } ?: "not done yet"
    if (phase == Phase.Good && !short) return "Good time, $last"
    if (phase == Phase.Late) return "Been a while, $last"
    return last.replaceFirstChar { it.uppercase() }
}

/** Everyone who takes turns with a task, in order. Empty when it doesn't apply. */
fun turnsOf(task: Task, members: List<Member>): List<Member> {
    if (task.recurrence == null) return emptyList()
    return task.turns.mapNotNull { id -> members.find { it.id == id } }.takeIf { it.size > 1 } ?: emptyList()
}

/** Whose turn it is after the current one. Skips who can’t sign in, they keep their place. */
fun nextTurn(task: Task, members: List<Member>): Member? {
    val people = turnsOf(task, members)
    val from = people.indexOfFirst { it.id == task.assigneeId } + 1
    return (people.drop(from) + people.take(from)).find { !it.disabled }
}

enum class Repeat(val title: String) { Day("every day"), Week("every week"), Fortnight("every 2 weeks"), Month("every month") }

/** Make a task repeat from its date, or from today. */
fun repeating(schedule: Schedule, repeat: Repeat, today: String): Schedule {
    val from = schedule.dueDate ?: today
    return schedule.copy(dueDate = from, recurrence = when (repeat) {
        Repeat.Day -> "FREQ=DAILY"
        Repeat.Week -> "FREQ=WEEKLY"
        Repeat.Fortnight -> "FREQ=WEEKLY;INTERVAL=2"
        Repeat.Month -> "FREQ=MONTHLY;BYMONTHDAY=${dayOf(from)}"
    })
}
