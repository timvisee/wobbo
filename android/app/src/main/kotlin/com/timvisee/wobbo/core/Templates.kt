// Templates of projects and tasks. Dates in them count from a day, such as the day
// you leave for a packing list, which is picked when using the template. See
// `web/src/lib/templates.ts`.
@file:OptIn(ExperimentalSerializationApi::class)

package com.timvisee.wobbo.core

import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.EncodeDefault.Mode.NEVER
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlin.math.abs

/** Leaving something out means the default. */
@Serializable
data class TemplateTask(
    val content: String,
    @EncodeDefault(NEVER) val description: String = "",
    @EncodeDefault(NEVER) val priority: Int = 4,
    @EncodeDefault(NEVER) val labels: List<String> = emptyList(),
    @EncodeDefault(NEVER) val dueTime: String? = null,
    @EncodeDefault(NEVER) val recurrence: String? = null,
    @EncodeDefault(NEVER) val assigneeId: String? = null,
    @EncodeDefault(NEVER) val turns: List<String> = emptyList(),
    /** When it is due, in days from the day. */
    @EncodeDefault(NEVER) val day: Int? = null,
    /** Until when it is hidden, in days from the day. */
    @EncodeDefault(NEVER) val wait: Int? = null,
    /** Position in the list of the task that it waits for. */
    @EncodeDefault(NEVER) val after: Int? = null,
    /** What its ID was, if others have a link to it. */
    @EncodeDefault(NEVER) val was: String? = null,
    /** Position in the list of sections. */
    @EncodeDefault(NEVER) val section: Int? = null,
    /** Position in the list of tasks, always an earlier one. */
    @EncodeDefault(NEVER) val parent: Int? = null,
)

@Serializable
data class TemplateLook(
    @EncodeDefault(NEVER) val tint: String? = null,
    @EncodeDefault(NEVER) val header: String? = null,
    @EncodeDefault(NEVER) val emoji: String? = null,
)

@Serializable
data class TemplateData(
    val version: Int = 1,
    val kind: String = "project",
    val color: String = "gray",
    val layout: String = "list",
    /** Without a picture. */
    @EncodeDefault(NEVER) val look: TemplateLook? = null,
    val sections: List<String> = emptyList(),
    val tasks: List<TemplateTask> = emptyList(),
) {
    val hasDates get() = tasks.any { it.day != null || it.wait != null }
}

/** What tasks got from a template that is being changed, by ID. */
@Serializable
data class Given(val day: Int? = null, val assigneeId: String? = null, val turns: List<String> = emptyList(), val dueDate: String? = null)

/** What the tasks of a [template] got, from what was sent for each. */
fun givenTo(template: TemplateData, inputs: List<JsonObject>) = template.tasks.mapIndexed { i, task -> inputs[i]["id"].text!! to Given(task.day, task.assigneeId, task.turns, inputs[i]["due_date"].text) }.toMap()

/** What the server remembers about a project that is only there to change a template. */
@Serializable
data class Editing(val template: String, val day: String, val given: Map<String, Given> = emptyMap())

/** Make a template, with dates relative to a day. Changing one keeps what was [given], unless that changed. */
fun snapshot(project: Project?, sections: List<Section>, tasks: List<Task>, day: String, given: Map<String, Given> = emptyMap()): TemplateData {
    val included = tasks.map { it.id }.toSet()
    val children = tasks.sortedBy { it.position }.groupBy { task -> task.parentId?.takeIf { it in included } }
    val result = mutableListOf<TemplateTask>()
    val indexes = HashMap<String, Int>()
    fun add(task: Task, parent: Int?) {
        val from = given[task.id]
        val due = task.dueDate?.let { daysBetween(day, it) }
        result += TemplateTask(
            content = task.content, description = task.description, priority = task.priority, labels = task.labels, dueTime = task.dueTime, recurrence = task.recurrence,
            // Others have no access to the project that is only there to change it.
            assigneeId = task.assigneeId ?: from?.assigneeId,
            turns = task.turns.ifEmpty { from?.turns?.takeIf { task.recurrence != null } ?: emptyList() },
            // A repeating task got the first day that fits, which isn't the one in the template.
            day = if (due != null && from?.day != null && from.dueDate == task.dueDate) from.day else due,
            wait = task.waitUntil?.let { daysBetween(day, it) },
            section = if (parent == null) sections.indexOfFirst { it.id == task.sectionId }.takeIf { it >= 0 } else null,
            parent = parent,
        )
        val index = result.lastIndex
        indexes[task.id] = index
        children[task.id]?.forEach { add(it, index) }
    }
    children[null]?.forEach { add(it, null) }
    for (task in tasks) {
        val after = indexes[task.waitsFor ?: continue] ?: continue
        val index = indexes.getValue(task.id)
        result[index] = result[index].copy(after = after)
    }
    val texts = result.map { "${it.content}\n${it.description}" }.filter { "?task=" in it }
    if (texts.isNotEmpty()) for ((id, index) in indexes) if (texts.any { "?task=$id" in it }) result[index] = result[index].copy(was = id)
    return TemplateData(
        kind = if (project != null) "project" else "task", color = project?.color ?: "gray", layout = project?.layout ?: "list",
        look = project?.look?.withoutImage()?.let { TemplateLook(it.tint, it.header, it.emoji) }, sections = sections.map { it.name }, tasks = result,
    )
}

/** The day that dates most likely count from: that of the task, or the last one. */
fun suggestDay(tasks: List<Task>, single: Boolean): String? {
    val dated = tasks.filter { it.dueDate != null }
    if (dated.isEmpty()) return null
    val ids = tasks.map { it.id }.toSet()
    if (single) tasks.find { it.parentId == null || it.parentId !in ids }?.dueDate?.let { return it }
    return dated.filter { it.recurrence == null }.maxOfOrNull { it.dueDate!! } ?: dated.minOf { it.dueDate!! }
}

/** The first day to use a template for without anything being due already. */
fun firstDay(data: TemplateData, today: String): String = addDays(today, maxOf(0, data.tasks.maxOfOrNull { -(it.day ?: 0) } ?: 0))

/** The first day on or after a date that fits how a task repeats. */
fun fit(rule: String?, date: String): String {
    val parts = ruleParts(rule.orEmpty())
    val byDay = parts["BYDAY"]
    val month = parts["BYMONTHDAY"]?.toInt()
    fun fits(date: String) = when {
        byDay != null && byDay.any { it.isDigit() } -> date == nthWeekday(date, byDay.dropLast(2).toInt(), DAY_CODES.indexOf(byDay.takeLast(2)))
        byDay != null -> DAY_CODES[weekday(date)] in byDay.split(',')
        month != null && parts["FREQ"] == "MONTHLY" -> dayOf(date) == if (month < 0) daysInMonth(date) else minOf(month, daysInMonth(date))
        else -> true
    }
    return (0 until 36).map { addDays(date, it) }.firstOrNull(::fits) ?: date
}

fun dateOf(task: TemplateTask, on: String): String? = task.day?.let { fit(task.recurrence, addDays(on, it)) }

/** The tasks to add for a template, parents first. */
fun expand(data: TemplateData, on: String, projectId: String, sections: List<String>, people: List<String>, newId: () -> String): List<JsonObject> {
    val ids = data.tasks.map { newId() }
    val became = data.tasks.mapIndexedNotNull { i, task -> task.was?.let { it to ids[i] } }.toMap()
    return data.tasks.mapIndexed { i, item ->
        JsonObject(buildMap {
            putAll(jsonOf("id" to ids[i], "content" to relink(item.content, became), "project_id" to projectId, "due_date" to dateOf(item, on)))
            if (item.description.isNotEmpty()) put("description", toJson(relink(item.description, became)))
            if (item.priority != 4) put("priority", toJson(item.priority))
            if (item.labels.isNotEmpty()) put("labels", toJson(item.labels))
            if (item.dueTime != null) put("due_time", toJson(item.dueTime))
            if (item.recurrence != null) put("recurrence", toJson(item.recurrence))
            if (item.assigneeId in people) put("assignee_id", toJson(item.assigneeId))
            if (item.turns.isNotEmpty() && item.turns.all { it in people }) put("turns", toJson(item.turns))
            if (item.parent != null) put("parent_id", toJson(ids[item.parent])) else put("section_id", toJson(item.section?.let { sections.getOrNull(it) }))
            if (item.wait != null) put("wait_until", toJson(addDays(on, item.wait)))
            if (item.after != null) put("waits_for", toJson(ids[item.after]))
        })
    }
}

/** Such as "3 days before". */
fun describeDays(days: Int): String {
    if (days == 0) return "on the day"
    val n = abs(days)
    return "${if (n % 7 == 0) plural(n / 7, "week") else plural(n, "day")} ${if (days < 0) "before" else "after"}"
}

fun describe(data: TemplateData): String =
    if (data.kind == "task") if (data.tasks.size > 1) "A task with ${plural(data.tasks.size - 1, "subtask")}" else "A task"
    else plural(data.tasks.size, "task") + if (data.sections.isNotEmpty()) ", ${plural(data.sections.size, "section")}" else ""

// Examples, to get an idea of what templates are for. Each line is a task, with
// when it is due and how it repeats.

private fun example(name: String, color: String, vararg sections: Pair<String, List<String>>) = Template("", name, TemplateData(
    color = color, sections = sections.map { it.first },
    tasks = sections.flatMapIndexed { section, (_, lines) -> lines.map { line ->
        val parts = line.split('|')
        TemplateTask(parts[0], section = section, day = parts.getOrNull(1)?.toInt(), recurrence = parts.getOrNull(2))
    } },
))

val EXAMPLES = listOf(
    example("Packing list", "blue",
        "Before leaving" to listOf("Check passports and tickets|-14", "Ask someone to water the plants|-7", "Do the laundry|-2", "Empty the fridge|-1", "Take out the trash|0"),
        "Clothes" to listOf("Underwear and socks", "Shirts", "Something warm", "Rain jacket", "Swimwear"),
        "Toiletries" to listOf("Toothbrush and toothpaste", "Medicine", "Sunscreen"),
        "Hand luggage" to listOf("Passport", "Wallet", "Chargers", "Headphones", "Something to read")),
    example("Moving house", "orange",
        "Weeks before" to listOf("Book movers or a van|-42", "Collect boxes|-35", "Arrange internet for the new place|-28", "Pack what you rarely use|-21", "Pass on the new address|-14"),
        "Last week" to listOf("Pack the kitchen|-3", "Defrost the freezer|-2", "Pack a bag for the first night|-1"),
        "Moving day" to listOf("Read the meters|0", "Hand over the keys|0"),
        "After" to listOf("Set up the beds|0", "Change the address on documents|7", "Recycle the boxes|14")),
    example("Weekly cleaning", "teal",
        "Every week" to listOf("Vacuum the floors|0|FREQ=WEEKLY", "Clean the bathroom|0|FREQ=WEEKLY", "Clean the kitchen|1|FREQ=WEEKLY", "Change the towels|1|FREQ=WEEKLY"),
        "Now and then" to listOf("Change the bed sheets|0|FREQ=WEEKLY;INTERVAL=2;FLEX=1", "Clean the fridge|7|FREQ=MONTHLY;FLEX=1", "Wash the windows|14|FREQ=MONTHLY;INTERVAL=3;FLEX=1")),
)
