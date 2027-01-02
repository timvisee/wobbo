// What others did that is about the user, and what is due. See `notices.ts`,
// `activity.ts` and `due.ts` in `web/src/lib`.

package com.timvisee.wobbo.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.JsonArray

@Serializable
data class Notice(
    val id: String, val kind: String, val taskId: String? = null, val projectId: String = "",
    /** The name of the task or project. */
    val name: String = "",
    val actorId: String? = null, val actor: String? = null,
    /** The start of a comment. */
    val body: String = "",
    val due: String? = null, val at: Long = 0, val readAt: Long? = null,
)

@Serializable
data class NoticePage(val items: List<Notice> = emptyList(), val nextCursor: String? = null)

/** Of the same kind, when someone assigns a whole list at once. */
data class NoticeGroup(val first: Notice, val ids: List<String>, val unread: Boolean)

private const val TOGETHER_MS = 10 * 60_000L
private const val FEW = 4

fun groupNotices(items: List<Notice>, isRead: (Notice) -> Boolean): List<NoticeGroup> {
    val groups = mutableListOf<MutableList<Notice>>()
    for (item in items) {
        val last = groups.lastOrNull()?.last()
        val same = last != null && item.kind == "assigned" && last.kind == "assigned" && last.actorId == item.actorId && last.actor == item.actor
        if (same && last.at - item.at < TOGETHER_MS && isRead(last) == isRead(item)) groups.last() += item else groups += mutableListOf(item)
    }
    return groups.flatMap { group -> if (group.size < FEW) group.map { listOf(it) } else listOf(group) }
        .map { group -> NoticeGroup(group[0], group.map { it.id }, !isRead(group[0])) }
}

/** Something stopped working, and these can't be turned off. This is where to do something about it, on the website. */
val PROBLEMS = mapOf("sync" to "/settings/data", "sync_off" to "/settings/data", "problem" to "/admin")

/** The first line, which is the name of the task for most. */
fun titleOf(notice: Notice): String = when (notice.kind) {
    "sync" -> "Syncing needs your attention"
    "sync_off" -> "Syncing is turned off"
    "problem" -> notice.body.substringBefore('\n')
    else -> notice.name
}

fun describeNotice(notice: Notice, today: String): String {
    val who = notice.actor?.ifEmpty { null } ?: "Someone"
    return when (notice.kind) {
        "assigned" -> "$who assigned this to you"
        "turn" -> "It’s your turn"
        "comment" -> "$who: ${plainOf(notice.body)}"
        "joined" -> "$who joined this project"
        "added" -> "$who added you to this project"
        "owner" -> "$who made you the owner of this project"
        "same" -> "$who has this project too. Share it with them, so you both use the same one"
        "sync", "sync_off" -> notice.body
        // After the title.
        "problem" -> notice.body.substringAfter('\n')
        else -> {
            val parts = notice.due.orEmpty().split('T')
            if (parts.size > 1) "Due ${if (parts[0] == today) "" else "${inText(parts[0], today)} "}at ${formatTime(parts[1])}" else "Due"
        }
    }
}

/** What stays unread after reading these. There is one for each notification. */
fun without(unread: List<String>, subjects: List<String>): List<String> = unread.toMutableList().apply { subjects.forEach { remove(it) } }

// Reminders.

/** When a task is due, as the server says it too. */
fun describeDue(date: String, time: String, today: String): String = when (date) {
    today -> formatTime(time)
    addDays(today, 1) -> "Tomorrow at ${formatTime(time)}"
    else -> "${format(date, "EEEEdMMMM")} at ${formatTime(time)}"
}

/** The moment to remind of something due, in milliseconds. A day before is at the same time, also when the clocks change. */
fun reminderAt(date: String, time: String, minutesBefore: Int, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): Long {
    val (hour, minute) = time.split(':').map { it.toInt() }
    return date.toDate().minusDays(minutesBefore / 1440L).atTime(hour, minute).atZone(zone).toInstant().toEpochMilli() - minutesBefore % 1440 * 60_000L
}

// The log of what happened to tasks.

@Serializable
data class Actor(val id: String? = null, val name: String = "")

@Serializable
data class Entry(
    val id: String, val projectId: String, val taskId: String? = null, val user: Actor? = null, val at: Long = 0, val kind: String = "", val content: String = "",
    val changes: JsonObject = JsonObject(emptyMap()), val task: String = "open",
)

@Serializable
data class ActivityPage(val items: List<Entry> = emptyList(), val nextCursor: String? = null)

private fun listing(parts: List<String>) = if (parts.size < 2) parts.joinToString("") else "${parts.dropLast(1).joinToString(", ")} and ${parts.last()}"

private fun whenText(schedule: Schedule, today: String): String =
    formatSchedule(schedule, today).let { text -> if (Regex("^(Today|Tomorrow|Yesterday)").containsMatchIn(text)) text.replaceFirstChar { it.lowercase() } else text }

private fun JsonObject.change(name: String) = (this[name] as? JsonObject)?.let { it["from"] to it["to"] }
private fun kotlinx.serialization.json.JsonElement?.schedule() = json.decodeFromJsonElement(Schedule.serializer(), this ?: JsonObject(emptyMap()))
private fun kotlinx.serialization.json.JsonElement?.strings() = (this as? JsonArray)?.mapNotNull { it.text }.orEmpty()

/** What someone did, such as “renamed it”. */
fun changed(changes: JsonObject, today: String, me: String?): List<String> = buildList {
    changes.change("content")?.let { (from, to) -> add("renamed it from “${plainOf(from.text.orEmpty())}” to “${plainOf(to.text.orEmpty())}”") }
    changes.change("due")?.let { (old, new) ->
        val from = old.schedule()
        val to = new.schedule()
        if (from.dueDate != to.dueDate || from.dueTime != to.dueTime) {
            add(if (to.dueDate == null) "removed its date" else "${if (from.dueDate != null) "moved it to" else "scheduled it for"} ${whenText(to, today)}")
        }
        if (from.recurrence != to.recurrence && (to.recurrence != null || to.dueDate != null)) {
            add(to.recurrence?.let { "made it repeat ${describeRule(it)}" } ?: "stopped it from repeating")
        }
    }
    changes.change("priority")?.let { (_, to) ->
        val level = (to as? JsonPrimitive)?.intOrNull ?: 4
        add(if (level == 4) "removed its priority" else "set its priority to ${PRIORITY_NAMES.getOrElse(level) { "none" }.lowercase()}")
    }
    changes.change("assignee")?.let { (_, to) ->
        add((to as? JsonObject)?.let { "assigned it to ${if (it["id"].text == me) "you" else it["name"].text}" } ?: "unassigned it")
    }
    changes.change("labels")?.let { (from, to) ->
        val added = to.strings() - from.strings().toSet()
        val removed = from.strings() - to.strings().toSet()
        if (added.isNotEmpty()) add("added ${added.joinToString(" ") { "@$it" }}")
        if (removed.isNotEmpty()) add("removed ${removed.joinToString(" ") { "@$it" }}")
    }
    /** These have names. They are empty if it's gone already. */
    fun named(name: String, none: String, some: (String) -> String, other: String) = changes.change(name)?.let { (_, to) ->
        add(if (to == null || to is JsonNull) none else to.text?.ifEmpty { null }?.let(some) ?: other)
    }
    named("section", "moved it out of its section", { "moved it to the section “$it”" }, "moved it to another section")
    named("parent", "made it a task of its own", { "made it part of “$it”" }, "made it part of another task")
    changes.change("wait_until")?.let { (_, to) -> add(to.text?.let { "hid it until ${whenText(Schedule(it), today)}" } ?: "stopped hiding it until a date") }
    named("waits_for", "made it no longer wait for another task", { "made it wait for “$it”" }, "made it wait for another task")
    if ((changes["description"] as? JsonPrimitive)?.booleanOrNull == true) add("changed its description")
    if ((changes["turns"] as? JsonPrimitive)?.booleanOrNull == true) add("changed who takes turns")
}

/** What happened, to go after the name of who did it. */
fun describe(entry: Entry, today: String, me: String?, projectName: (String) -> String?): String {
    val other = entry.changes["project_id"].text?.let(projectName) ?: "another project"
    return when (entry.kind) {
        "added" -> "added it"
        "deleted" -> "deleted it"
        "restored" -> "took it out of the trash"
        "reopened" -> "reopened it"
        "commented" -> "commented on it"
        "moved_here" -> "moved it here from $other"
        "moved_away" -> "moved it to $other"
        "summary" -> "${entry.changes["what"].text ?: "changed"} ${(entry.changes["count"] as? JsonPrimitive)?.content} tasks"
        "completed" -> {
            val due = entry.changes.change("due")?.second?.schedule()?.takeIf { it.dueDate != null }?.let { whenText(it, today) }
            val turn = (entry.changes.change("assignee")?.second as? JsonObject)?.let { if (it["id"].text == me) "your turn" else "${it["name"].text}’s turn" }
            val next = listOfNotNull(due, turn)
            if (next.isEmpty()) "completed it" else "completed it, next ${if (due != null && Regex("^[\\dA-Z]").containsMatchIn(due)) "on " else ""}${next.joinToString(", ")}"
        }
        else -> listing(changed(entry.changes, today, me)).ifEmpty { "changed it" }
    }
}

fun who(entry: Entry, me: String?): String = entry.user?.let { if (it.id != null && it.id == me) "You" else it.name } ?: "Someone"

/** How long ago, as a date after a day or two. */
fun ago(at: Long, now: Long, today: String): String {
    val minutes = (now - at) / 60_000
    val date = localDate(at)
    return when {
        minutes < 1 -> "just now"
        minutes < 60 -> "${plural(minutes.toInt(), "minute")} ago"
        date == today -> "${plural((minutes / 60).toInt(), "hour")} ago"
        else -> inText(date, today)
    }
}

/** The same thing that someone did to several tasks after each other. */
data class EntryGroup(val id: String, val text: String, val entries: List<Entry>)

private const val HOUR_MS = 3_600_000L
private val ABOUT_IT = Regex("^\\w+ it\\b")
private val MORE_ABOUT_IT = Regex("\\bit.*\\bits?\\b")

/** Only gave it another day, as happens to a lot of tasks when plans change. */
private fun isMoved(entry: Entry): Boolean {
    if (entry.kind != "changed" || entry.changes.keys != setOf("due")) return false
    val (from, to) = entry.changes.change("due")?.let { it.first.schedule() to it.second.schedule() } ?: return false
    return from.dueDate != null && to.dueDate != null && from.dueDate != to.dueDate && from.recurrence == to.recurrence
}

/** What someone did many times in a row goes together, such as adding a whole list. */
fun grouped(entries: List<Entry>, today: String, me: String?, most: Int = 3, projectName: (String) -> String?): List<EntryGroup> {
    class Building(val key: String, val text: String, val entries: MutableList<Entry>)
    fun text(entry: Entry) = describe(entry, today, me, projectName)
    val groups = mutableListOf<Building>()
    for (entry in entries) {
        // When it comes back, or the day it moved to, can differ.
        val same = if (entry.kind == "completed") "completed it" else if (isMoved(entry)) "moved it to another day" else text(entry)
        val key = "${entry.user?.id ?: entry.user?.name} ${entry.projectId} $same"
        val last = groups.lastOrNull()
        // Only sentences that can be about several tasks, such as “moved it to Friday”.
        if (last?.key == key && entry.taskId != null && ABOUT_IT.containsMatchIn(same) && !MORE_ABOUT_IT.containsMatchIn(same) && last.entries.last().at - entry.at < HOUR_MS) last.entries += entry
        else groups += Building(key, same, mutableListOf(entry))
    }
    return groups.flatMap { group ->
        val all = group.entries
        if (all.size <= most) return@flatMap all.map { EntryGroup(it.id, text(it), listOf(it)) }
        val first = text(all[0])
        val base = if (isMoved(all[0]) && all.all { text(it) == first }) first else group.text
        // The same task may be in there more than once.
        val count = all.map { it.taskId }.toSet().size
        listOf(EntryGroup(all[0].id, base.replaceFirst(Regex("\\bit\\b"), if (count == 1) "a task" else "$count tasks"), all))
    }
}
