// How to show tasks on a page: in which order and in which groups. See `web/src/lib/views.ts`.

package com.timvisee.wobbo.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull

enum class Sort(val title: String) { Manual("Manual"), Date("Date"), Priority("Priority"), Name("Name"), Added("Newest first"), Wait("Back first");
    val key get() = name.lowercase()
}
enum class GroupBy(val title: String) { Section("Section"), None("Nothing"), Date("Date"), Priority("Priority"), Person("Person"), Label("Label"), Project("Project");
    val key get() = name.lowercase()
}

data class View(val sort: Sort, val group: GroupBy, val waiting: Boolean = false, val completed: Boolean = false, val others: Boolean = true)

private val SORTS = listOf(Sort.Date, Sort.Priority, Sort.Name, Sort.Added)
private val GROUPS = listOf(GroupBy.None, GroupBy.Date, GroupBy.Priority, GroupBy.Project, GroupBy.Label)

/** Without changes by the user. The first options are the usual ones. */
enum class Page(val sorts: List<Sort>, val groups: List<GroupBy>, val usual: View) {
    Project(
        listOf(Sort.Manual) + SORTS, listOf(GroupBy.Section, GroupBy.None, GroupBy.Date, GroupBy.Priority, GroupBy.Person, GroupBy.Label),
        View(Sort.Manual, GroupBy.Section),
    ),
    Today(SORTS, listOf(GroupBy.Date, GroupBy.None, GroupBy.Priority, GroupBy.Project, GroupBy.Label), View(Sort.Date, GroupBy.Date, others = false)),
    Upcoming(SORTS, emptyList(), View(Sort.Date, GroupBy.Date, others = false)),
    Assigned(SORTS, GROUPS, View(Sort.Date, GroupBy.None)),
    Waiting(listOf(Sort.Wait) + SORTS, GROUPS, View(Sort.Wait, GroupBy.None, waiting = true)),
    Label(SORTS, GROUPS - GroupBy.Label, View(Sort.Date, GroupBy.None));

    val key get() = name.lowercase()
}

/** Fill in what the user didn't change. Skips options that don't exist here, or not anymore. */
fun complete(page: Page, changes: JsonObject?): View {
    fun flag(name: String) = (changes?.get(name) as? JsonPrimitive)?.booleanOrNull
    val usual = page.usual
    return View(
        sort = page.sorts.find { it.key == changes?.get("sort").text } ?: usual.sort,
        group = page.groups.find { it.key == changes?.get("group").text } ?: usual.group,
        waiting = flag("waiting") ?: usual.waiting,
        completed = flag("completed") ?: usual.completed,
        others = flag("others") ?: usual.others,
    )
}

/** What differs from the default, which is all that is stored. */
fun changesOf(page: Page, view: View): JsonObject {
    fun fields(view: View) = jsonOf("sort" to view.sort.key, "group" to view.group.key, "waiting" to view.waiting, "completed" to view.completed, "others" to view.others)
    val usual = fields(page.usual)
    return JsonObject(fields(view).filter { (name, value) -> usual[name] != value })
}

/** Whether it's up to someone else. Without anyone assigned it's for everyone. */
/**
 * An order from the screen, with the tasks that aren't on it put back after the one
 * they followed. Such as those that wait, which would end up last otherwise.
 */
fun withHidden(ids: List<String>, tasks: List<Task>, movedId: String? = null, sectionId: String? = null): List<String> {
    val shown = ids.toSet()
    val listed = tasks.filter { it.id in shown && it.id != movedId }
    val first = listed.firstOrNull() ?: return ids
    val sections = listed.map { it.sectionId }.toSet() + if (movedId != null) setOf(sectionId) else emptySet()
    val before = tasks.filter { it.id != movedId && it.projectId == first.projectId && it.parentId == first.parentId && it.sectionId in sections }.sortedBy { it.position }
    val order = ids.toMutableList()
    before.forEachIndexed { i, task -> if (task.id !in shown) order.add(if (i > 0) order.indexOf(before[i - 1].id) + 1 else 0, task.id) }
    return order
}

fun isForOther(task: Task, me: String?) = task.assigneeId != null && task.assigneeId != me

data class TaskGroup(
    val key: String,
    val title: String,
    val tasks: List<Task>,
    /** What tasks in this group have in common, to add or move one there. */
    val input: JsonObject? = null,
)

/** Split up tasks. Groups without any are left out, unless [all] that can be moved to are needed. */
fun groupTasks(tasks: List<Task>, by: GroupBy, today: String, people: List<Member>, projects: List<Project>, all: Boolean = false): List<TaskGroup> {
    fun group(key: String, title: String, input: JsonObject? = null, includes: (Task) -> Boolean) = TaskGroup(key, title, tasks.filter(includes), input)
    val groups = when (by) {
        GroupBy.Date -> {
            val tomorrow = addDays(today, 1)
            val week = addDays(today, 7)
            listOf(
                group("overdue", "Overdue") { isOverdue(it, today) },
                // Including flexible ones that could have been done before.
                group("today", "Today", jsonOf("due_date" to today)) { it.dueDate != null && it.dueDate <= today && !isOverdue(it, today) },
                group("tomorrow", "Tomorrow", jsonOf("due_date" to tomorrow)) { it.dueDate == tomorrow },
                group("week", "Next 7 days") { it.dueDate != null && it.dueDate > tomorrow && it.dueDate <= week },
                group("later", "Later") { it.dueDate != null && it.dueDate > week },
                group("none", "No date", jsonOf("due_date" to null)) { it.dueDate == null },
            )
        }
        GroupBy.Priority -> (1..4).map { priority ->
            group("$priority", if (priority == 4) "No priority" else PRIORITY_NAMES[priority], jsonOf("priority" to priority)) { it.priority == priority }
        }
        GroupBy.Person -> people.map { person -> group(person.id, person.name, jsonOf("assignee_id" to person.id)) { it.assigneeId == person.id } } +
            group("none", "Nobody", jsonOf("assignee_id" to null)) { it.assigneeId == null }
        GroupBy.Label -> tasks.flatMap { it.labels }.distinct().sortedWith(natural).map { label -> group("@$label", "@$label") { label in it.labels } } +
            group("none", "No label") { it.labels.isEmpty() }
        GroupBy.Project -> projects.map { project -> group(project.id, project.name) { it.projectId == project.id } }
        GroupBy.None, GroupBy.Section -> return listOf(TaskGroup("all", "", tasks))
    }
    return groups.filter { it.tasks.isNotEmpty() || (all && it.input != null) }
}

val byPosition: Comparator<Task> = compareBy<Task> { it.position }.thenBy { it.createdAt }
/** By date and time, tasks without either go last. */
val byDate: Comparator<Task> = compareBy<Task> { it.dueDate ?: "9999" }.thenBy { it.dueTime ?: "99" }.thenBy { it.priority }.then(byPosition)

/** Such as “Step 2” before “Step 10”. */
val natural = Comparator<String> { a, b -> Formatting.names.compare(a, b) }

/** Without the help of Android. */
val simpleOrder = Comparator<String> { a, b ->
    var i = 0
    var j = 0
    while (i < a.length && j < b.length) {
        if (a[i].isDigit() && b[j].isDigit()) {
            val first = a.drop(i).takeWhile { it.isDigit() }
            val second = b.drop(j).takeWhile { it.isDigit() }
            val order = first.trimStart('0').let { x -> second.trimStart('0').let { y -> compareValuesBy(x, y, { it.length }, { it }) } }
            if (order != 0) return@Comparator order
            i += first.length
            j += second.length
        } else {
            val order = fold(a[i].toString()).compareTo(fold(b[j].toString()))
            if (order != 0) return@Comparator order
            i++
            j++
        }
    }
    (a.length - i) - (b.length - j)
}

fun comparatorOf(sort: Sort): Comparator<Task> = when (sort) {
    Sort.Manual -> byPosition
    Sort.Date -> byDate
    Sort.Priority -> compareBy<Task> { it.priority }.then(byDate)
    Sort.Name -> Comparator<Task> { a, b -> natural.compare(a.content, b.content) }.then(byPosition)
    Sort.Added -> compareByDescending<Task> { it.createdAt }.then(byPosition)
    Sort.Wait -> compareBy<Task> { it.waitUntil ?: "9" }.then(byDate)
}
