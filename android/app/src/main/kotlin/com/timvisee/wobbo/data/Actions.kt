// Everything the user can change, also while offline. Each of these predicts what
// the server is going to do. The state is loaded again after, so a prediction only
// has to be right enough until then. See `web/src/lib/actions.ts`.

package com.timvisee.wobbo.data

import com.timvisee.wobbo.core.*
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement
import java.security.SecureRandom
import java.util.Base64

private val random = SecureRandom()

/** A UUIDv7. */
fun newId(): String {
    val bytes = ByteArray(16).also(random::nextBytes)
    val time = System.currentTimeMillis()
    for (i in 0..5) bytes[i] = (time shr (40 - i * 8)).toByte()
    bytes[6] = (bytes[6].toInt() and 0x0f or 0x70).toByte()
    bytes[8] = (bytes[8].toInt() and 0x3f or 0x80).toByte()
    val hex = bytes.joinToString("") { "%02x".format(it) }
    return "${hex.take(8)}-${hex.substring(8, 12)}-${hex.substring(12, 16)}-${hex.substring(16, 20)}-${hex.drop(20)}"
}

private fun <T> List<T>.last(position: (T) -> Double) = (maxOfOrNull(position) ?: 0.0).coerceAtLeast(0.0) + 1
private val JsonObject.moves get() = "project_id" in this || "section_id" in this

// What changes do to the state.

fun Data.mapTasks(change: (Task) -> Task): Data = copy(tasks = tasks.map(change))

/** Leave out who isn't in the project. Nobody takes turns alone. */
private fun Data.keepMembers(turns: List<String>, projectId: String) = turns.filter { person(projectId, it) != null }.takeIf { it.size > 1 } ?: emptyList()

/** Add tasks, given parents first. */
fun Data.adding(inputs: List<JsonObject>, at: Long): Data {
    val added = LinkedHashMap<String, Task>()
    var position = tasks.last { it.position }
    val existing = tasks.associateBy { it.id }
    for (input in inputs) {
        val base = Task(id = input["id"].text!!, projectId = inbox?.id.orEmpty(), content = "", createdBy = user?.id, position = position++, createdAt = at)
        // Fields that are not part of a task are ignored, such as when it was added.
        var task = base.with<Task>(JsonObject(input - "at"))
        (existing[task.parentId] ?: added[task.parentId])?.let { task = task.copy(projectId = it.projectId, sectionId = it.sectionId) }
        added[task.id] = task
    }
    return copy(tasks = tasks + added.values)
}

fun Data.changing(id: String, input: JsonObject): Data {
    val before = task(id) ?: return this
    var after = before.with<Task>(input)
    if (after.dueDate == null) after = after.copy(dueTime = null, recurrence = null)
    val moves = after.projectId != before.projectId || ("section_id" in input && after.sectionId != before.sectionId)
    if (!moves) return mapTasks { if (it.id == id) after else it }
    if (input["parent_id"].text == null) after = after.copy(parentId = null)
    val along = descendantsOf(id).map { it.id }.toSet() + id
    return mapTasks {
        if (it.id !in along) it
        else (if (it.id == id) after else it).let { task ->
            task.copy(
                projectId = after.projectId, sectionId = after.sectionId,
                assigneeId = task.assigneeId?.takeIf { person(after.projectId, it) != null }, turns = keepMembers(task.turns, after.projectId),
            )
        }
    }
}

fun Data.removing(id: String): Data {
    val all = descendantsOf(id).map { it.id }.toSet() + id
    return copy(tasks = tasks.filter { it.id !in all }.map { if (it.waitsFor in all) it.copy(waitsFor = null) else it })
}

fun Data.completing(id: String, today: String, at: Long): Data {
    val task = task(id) ?: return this
    val below = descendantsOf(id).map { it.id }.toSet()
    val due = task.dueDate
    val next = if (task.recurrence != null && due != null) nextOccurrence(task.recurrence, due, today) else null
    if (next == null) return mapTasks { if (it.id == id) it.copy(completedAt = it.completedAt ?: at, lastDoneAt = at) else if (it.id in below) it.copy(completedAt = it.completedAt ?: at) else it }
    val turn = nextTurn(task, membersOf(task.projectId))
    return mapTasks {
        when {
            it.id == id -> it.copy(
                waitUntil = movedAlong(it.waitUntil, due!!, next), recurrence = ruleAfter(it.recurrence!!, due, next), dueDate = next,
                assigneeId = turn?.id ?: it.assigneeId, lastDoneAt = at,
            )
            it.id in below -> it.copy(completedAt = null)
            it.waitsFor == id || it.waitsFor in below -> it.copy(waitsFor = null)
            else -> it
        }
    }
}

private fun Data.waitingAgain(waiters: List<Pair<String, String>>): Data {
    val waits = waiters.toMap()
    return if (waits.isEmpty()) this else mapTasks { if (it.waitsFor == null && it.id in waits) it.copy(waitsFor = waits[it.id]) else it }
}

private fun Data.withoutProject(id: String) = copy(projects = projects.filter { it.id != id }, sections = sections.filter { it.projectId != id }, tasks = tasks.filter { it.projectId != id })

/** Which other tasks wait for one of these. */
private fun Data.waitersOf(ids: Set<String>) = tasks.filter { it.waitsFor in ids && it.id !in ids }.map { it.id to it.waitsFor!! }

/** Subtasks go along with their task, so leave them out when that is included. */
private fun Data.withoutSubtasks(tasks: List<Task>): List<Task> {
    val ids = tasks.map { it.id }.toSet()
    return tasks.filter { task -> ancestorsOf(task).none { it.id in ids } }
}

private fun count(tasks: List<Task>) = if (tasks.size == 1) "Task" else "${tasks.size} tasks"

/** What people can do in an account. */
class Actions(private val space: Space) {
    private val state get() = space.state.value
    private val data get() = state.data
    private fun tell(text: String, done: Boolean = false, undo: (() -> Unit)? = null) = space.tell(text, undo, done = done)

    // Tasks.

    /** Add tasks, given parents first. Returns their IDs. */
    fun addTasks(inputs: List<JsonObject>): List<String> {
        val at = System.currentTimeMillis()
        val all = inputs.map { input ->
            val withId = if (input["id"].text != null) input else input + jsonOf("id" to newId())
            if (withId["project_id"].text != null) withId else withId + jsonOf("project_id" to data.inbox?.id)
        }
        // A parent decides the project.
        val places = data.adding(all, at).tasks.associate { it.id to it.projectId }
        space.change(all.map { input ->
            val body = input + jsonOf("project_id" to places[input["id"].text], "at" to at)
            Step("POST", "/tasks", body, input["content"].text) { it.adding(listOf(input), at) }
        })
        return all.map { it["id"].text!! }
    }

    /** Move tasks that were just added above another one, those that are in the same place. */
    fun placeBefore(added: List<String>, other: String) {
        val next = state.task(other) ?: return
        val ids = added.filter { id -> state.task(id)?.let { it.projectId == next.projectId && it.sectionId == next.sectionId && it.parentId == next.parentId } == true }
        if (ids.isEmpty()) return
        // Without groups, sections are mixed.
        val mixed = next.parentId == null && state.project(next.projectId)?.let { state.viewOf(Page.Project, it).group } == GroupBy.None
        val list = state.data.tasks.filter { it.id !in ids && !it.isDone && it.projectId == next.projectId && (mixed || it.sectionId == next.sectionId) && it.parentId == next.parentId }.sortedWith(byPosition)
        reorder(list.flatMap { if (it.id == other) ids + other else listOf(it.id) })
    }

    fun addTask(input: JsonObject): String = addTasks(listOf(input)).first()

    private fun fieldsOf(task: Task) = jsonOf(
        "content" to task.content, "description" to task.description, "priority" to task.priority, "project_id" to task.projectId, "section_id" to task.sectionId, "parent_id" to task.parentId,
        "due_date" to task.dueDate, "due_time" to task.dueTime, "recurrence" to task.recurrence, "assignee_id" to task.assigneeId, "turns" to task.turns, "labels" to task.labels, "wait_until" to task.waitUntil, "waits_for" to task.waitsFor,
    )

    /** Copy a task along with its open subtasks. */
    fun duplicate(task: Task): String {
        val copies = HashMap<String, String>()
        val within = data.descendantsOf(task.id).map { it.id }.toSet()
        fun copied(each: Task): List<Task> = listOf(each) + state.subtasksOf(each.id).filter { !it.isDone }.flatMap(::copied)
        // Links to others keep going to the original.
        val ids = copied(task).associate { it.id to newId() }
        fun copy(original: Task, parentId: String?): List<JsonObject> {
            val id = ids.getValue(original.id)
            copies[original.id] = id
            // Copied subtasks wait for each other, as far as those are added before.
            val waitsFor = if (original.waitsFor in within) copies[original.waitsFor] else original.waitsFor
            return listOf(fieldsOf(original) + jsonOf("id" to id, "content" to relink(original.content, ids), "description" to relink(original.description, ids), "parent_id" to parentId, "waits_for" to waitsFor)) +
                state.subtasksOf(original.id).filter { !it.isDone }.flatMap { copy(it, id) }
        }
        return addTasks(copy(task, task.parentId)).first().also { tell("Task copied") }
    }

    private fun updateStep(task: Task, input: JsonObject) = Step("PATCH", "/tasks/${task.id}", input, task.content) { it.changing(task.id, input) }

    fun update(task: Task, input: JsonObject) = space.change(listOf(updateStep(task, input)))

    /** What to set to take back an input. Leaves the rest alone, as others may change that meanwhile. */
    private fun before(task: Task, input: JsonObject): JsonObject {
        val all = fieldsOf(task)
        val names = input.keys + (if (input.keys.any { it in SCHEDULE }) SCHEDULE else emptySet()) + (if (input.keys.any { it in WAIT }) WAIT else emptySet()) + if (input.moves) PLACE else emptySet()
        return JsonObject(names.associateWith { all[it] ?: JsonNull })
    }

    /** Take back moves, also for what is below these. */
    private fun undoMoves(tasks: List<Task>, input: (Task) -> JsonObject): List<Step> =
        tasks.map { updateStep(it, before(it, input(it))) } +
            tasks.flatMap { data.descendantsOf(it.id) }.filter { it.assigneeId != null || it.turns.isNotEmpty() }.map { updateStep(it, jsonOf("assignee_id" to it.assigneeId, "turns" to it.turns)) }

    /** Change several tasks. Can be undone when it says what was [done]. */
    fun update(tasks: List<Task>, done: String? = null, input: (Task) -> JsonObject) {
        // Moving a subtask by itself takes it out of its task.
        val moves = tasks.any { "project_id" in input(it) }
        val included = if (moves) data.withoutSubtasks(tasks) else tasks
        val undo = if (moves) undoMoves(included, input) else tasks.map { updateStep(it, before(it, input(it))) }
        space.change(included.map { updateStep(it, input(it)) })
        if (done != null) tell("${count(tasks)} $done") { space.change(undo) }
    }

    /** Move tasks to a project, for when that isn't on screen. */
    fun move(tasks: List<Task>, projectId: String, sectionId: String?) {
        val moved = data.withoutSubtasks(tasks).filter { it.parentId != null || it.projectId != projectId || it.sectionId != sectionId }
        val place = data.sections.find { it.id == sectionId }?.name ?: data.project(projectId)?.name ?: return
        if (moved.isEmpty()) return
        update(moved, "moved to $place") { jsonOf("project_id" to projectId, "section_id" to sectionId) }
    }

    fun setSchedule(tasks: List<Task>, schedule: Schedule, tellAbout: Boolean = false) {
        val input = json.encodeToJsonElement(schedule) as JsonObject
        update(tasks, if (!tellAbout) null else schedule.dueDate?.let { "moved to ${inText(it, state.today)}" } ?: "without a date") { input }
    }

    /** Hide tasks until a day, until another task is done, or both. */
    fun wait(tasks: List<Task>, input: JsonObject) {
        val until = formatWait(input["wait_until"].text, input["waits_for"].text, state.today) { state.task(it)?.content }
        update(tasks, if (until.isNotEmpty()) "hidden $until" else "no longer waiting") { input }
    }

    /** Let people take turns with a task, starting with who does it now. */
    fun setTurns(task: Task, turns: List<String>, repeat: Repeat? = null) {
        val starts = if (turns.isEmpty() || task.assigneeId in turns) task.assigneeId else turns[0]
        val schedule = if (repeat != null) json.encodeToJsonElement(repeating(task.schedule, repeat, state.today)) as JsonObject else JsonObject(emptyMap())
        update(task, jsonOf("turns" to turns, "assignee_id" to starts) + schedule)
    }

    /** Pass a task on to who is next, without completing it. */
    fun skipTurn(task: Task) {
        val next = nextTurn(task, state.membersOf(task.projectId)) ?: return
        update(task, jsonOf("assignee_id" to next.id))
        tell("Passed on to ${next.name}") { update(task, jsonOf("assignee_id" to task.assigneeId)) }
    }

    private fun restoreStep(tasks: List<Task>, waiters: List<Pair<String, String>> = emptyList()) = Step("POST", "/tasks/${tasks[0].id}/restore", null, tasks[0].content) { data ->
        space.gone.update { it - tasks[0].id }
        val sections = data.sections.map { it.id }.toSet()
        tasks.fold(data) { all, task ->
            if (all.task(task.id) != null) all
            else all.copy(tasks = all.tasks + task.copy(sectionId = task.sectionId?.takeIf { it in sections }, parentId = task.parentId?.takeIf { all.task(it) != null }))
        }.waitingAgain(waiters)
    }

    /** Restore from the trash, given a task followed by its subtasks. */
    fun restore(tasks: List<Task>) = space.change(listOf(restoreStep(tasks)))

    /** Delete what was only just added. */
    fun takeBack(ids: List<String>) = space.change(ids.filter { data.tasks.any { task -> task.id == it } }.map { id -> Step("DELETE", "/tasks/$id") { it.removing(id) } })

    fun delete(tasks: List<Task>) {
        val included = data.withoutSubtasks(tasks)
        val undo = included.map { task ->
            val all = listOf(task) + data.descendantsOf(task.id)
            restoreStep(all, data.waitersOf(all.map { it.id }.toSet()))
        }
        space.gone.update { it + included.map { task -> task.id } }
        space.change(included.map { task -> Step("DELETE", "/tasks/${task.id}") { it.removing(task.id) } })
        tell("${count(included)} deleted") { space.change(undo) }
    }

    /** Complete a repeating task for good, instead of moving it to the next time. */
    fun completeForever(task: Task) {
        update(task, jsonOf("recurrence" to null))
        val undo = updateStep(task, jsonOf("recurrence" to task.recurrence))
        data.task(task.id)?.let { complete(listOf(it), "Completed for good", undo) }
    }

    /** Returns how to undo it, which is offered in a message too. */
    fun complete(tasks: List<Task>, special: String? = null, undoSpecial: Step? = null): () -> Unit {
        class Completed(val task: Task) {
            val below = data.descendantsOf(task.id)
            val waiters = data.waitersOf(below.map { it.id }.toSet() + task.id)
            val next = if (task.recurrence != null && task.dueDate != null) nextOccurrence(task.recurrence, task.dueDate, state.today) else null
            val turn = nextTurn(task, state.membersOf(task.projectId))
        }
        val today = state.today
        val at = System.currentTimeMillis()
        val included = data.withoutSubtasks(tasks).map(::Completed)
        if (included.isEmpty()) return {}
        val ready = included.flatMap { it.waiters }.mapNotNull { state.task(it.first) }.filter { (it.waitUntil ?: "") <= today }
        val follows = if (ready.isEmpty()) "" else if (ready.size == 1) ", ${quoted(ready[0].name)} is up next" else ", ${ready.size} more tasks are up next"
        space.change(included.map { done ->
            val (id, dueDate) = done.task.id to done.task.dueDate
            Step("POST", "/tasks/$id/complete", jsonOf("today" to today, "due_date" to dueDate, "at" to at), done.task.content) { it.completing(id, today, at) }
        })
        val undo = {
            space.change(included.map { if (it.next != null) undoOccurrence(it.task, it.below, it.waiters) else reopenStep(it.task.copy(completedAt = at), own = true) } + listOfNotNull(undoSpecial))
        }
        val first = included[0]
        val text = if (tasks.size == 1 && first.next != null) {
            "Done, ${first.turn?.let { "${it.name} is next, " } ?: if (first.task.isFlexible) "again " else "next up "}${if (first.task.isFlexible) "around " else ""}${inText(first.next, today)}"
        } else special ?: "${count(tasks)} completed"
        tell("$text$follows", done = true, undo)
        return undo
    }

    /** Take back completing an occurrence of a recurring task. */
    private fun undoOccurrence(task: Task, below: List<Task>, released: List<Pair<String, String>>): Step {
        val done = below.filter { it.isDone }
        val body = jsonOf(
            "done" to done.map { jsonOf("id" to it.id, "completed_at" to it.completedAt) }, "assignee_id" to task.assigneeId, "wait_until" to task.waitUntil,
            "released" to released.map { JsonArray(listOf(toJson(it.first), toJson(it.second))) },
        )
        return Step("POST", "/tasks/${task.id}/reopen?due_date=${task.dueDate}&own=true", body, task.content) { data ->
            val times = done.associate { it.id to it.completedAt }
            data.mapTasks {
                if (it.id == task.id) it.copy(dueDate = task.dueDate, recurrence = task.recurrence, lastDoneAt = task.lastDoneAt, waitUntil = task.waitUntil, assigneeId = if (it.turns.isNotEmpty()) task.assigneeId else it.assigneeId)
                else if (it.id in times) it.copy(completedAt = times[it.id]) else it
            }.waitingAgain(released)
        }
    }

    /** Only if it's our [own], when undoing that. Someone else may have done it for real meanwhile. */
    private fun reopenStep(task: Task, own: Boolean = false) = Step("POST", "/tasks/${task.id}/reopen${if (own) "?own=true" else ""}", null, task.content) { before ->
        val data = if (before.task(task.id) == null) before.copy(tasks = before.tasks + task) else before
        val along = data.descendantsOf(task.id).filter { it.completedAt == task.completedAt }.map { it.id }.toSet() + data.ancestorsOf(task).map { it.id } + task.id
        data.mapTasks { if (it.id in along) it.copy(completedAt = null) else it }
    }

    /** Complete a task again as it was, without moving on when it repeats. */
    private fun completeAgain(task: Task) =
        Step("POST", "/tasks/${task.id}/complete", jsonOf("today" to state.today, "due_date" to task.dueDate, "at" to task.completedAt, "again" to true), task.content) { data ->
            val below = data.descendantsOf(task.id).map { it.id }.toSet() + task.id
            data.mapTasks { if (it.id in below) it.copy(completedAt = it.completedAt ?: task.completedAt) else it }
        }

    /** [others] that are completed may not be part of the state, so pass those that are known. */
    fun reopen(task: Task, others: List<Task> = emptyList()) {
        // Its parents are reopened too. Completing one also completes what is below it.
        val chain = generateSequence(task) { child -> child.parentId?.let { id -> state.task(id) ?: others.find { it.id == id } }?.takeIf { it.isDone } }.take(MAX_LEVELS * 2).toList()
        val undo = chain.filterIndexed { i, each -> chain.getOrNull(i + 1)?.completedAt != each.completedAt }
        space.change(listOf(reopenStep(task)))
        tell("Task reopened") { space.change(undo.map(::completeAgain)) }
    }

    /** Order tasks, moving one of them to another section or project if needed. */
    fun reorder(shown: List<String>, moved: Task? = null, projectId: String? = null, sectionId: String? = null) {
        val ids = withHidden(shown, state.data.tasks, moved?.id, sectionId)
        val target = moved?.takeIf { it.projectId != projectId || it.sectionId != sectionId || it.parentId != null }
            ?.let { jsonOf("task_id" to it.id, "project_id" to projectId, "section_id" to sectionId) }
        val body = if (target != null) jsonOf("ids" to ids, "target" to target) else jsonOf("ids" to ids)
        space.change("POST", "/tasks/reorder", body) { data ->
            val places = ids.withIndex().associate { (i, id) -> id to i.toDouble() }
            (if (target != null) data.changing(moved.id, jsonOf("project_id" to projectId, "section_id" to sectionId)) else data)
                .mapTasks { task -> places[task.id]?.let { task.copy(position = it) } ?: task }
        }
    }

    // Comments.

    private fun Data.changingComments(taskId: String, by: Int, change: (List<Comment>) -> List<Comment>) =
        copy(comments = comments + (taskId to change(comments[taskId].orEmpty()))).mapTasks { if (it.id == taskId) it.copy(commentCount = it.commentCount + by) else it }

    fun addComment(task: Task, content: String) {
        val comment = Comment(newId(), state.me, state.user?.name, content, System.currentTimeMillis())
        space.change("POST", "/tasks/${task.id}/comments", jsonOf("id" to comment.id, "at" to comment.createdAt, "content" to content), content) { it.changingComments(task.id, 1) { all -> all + comment } }
    }

    fun updateComment(task: Task, id: String, content: String) =
        space.change("PATCH", "/comments/$id", jsonOf("content" to content), content) { it.changingComments(task.id, 0) { all -> all.map { each -> if (each.id == id) each.copy(content = content) else each } } }

    fun deleteComment(task: Task, id: String) = space.change("DELETE", "/comments/$id") { it.changingComments(task.id, -1) { all -> all.filter { each -> each.id != id } } }

    // Projects.

    fun addProject(name: String, color: String, layout: String): String {
        val id = newId()
        space.change("POST", "/projects", jsonOf("id" to id, "name" to name, "color" to color, "layout" to layout), name) { it.addingProject(Project(id, name = name, color = color, layout = layout)) }
        return id
    }

    private fun Data.addingProject(project: Project): Data {
        val user = user!!
        return copy(projects = projects + project.copy(ownerId = user.id, position = projects.last { it.position }), members = members + (project.id to listOf(Member(user.id, user.name, user.email))))
    }

    fun update(project: Project, input: JsonObject) = space.change("PATCH", "/projects/${project.id}", input, project.name) { data ->
        data.copy(projects = data.projects.map { if (it.id == project.id) it.changed(input) else it })
    }

    fun delete(project: Project) = space.change("DELETE", "/projects/${project.id}") { it.withoutProject(project.id) }

    /** The server only hears about it once it can't be undone anymore. */
    fun deleteWithUndo(project: Project, onUndone: () -> Unit = {}) {
        val before = data
        val sections = before.sections.filter { it.projectId == project.id }
        val tasks = before.tasks.filter { it.projectId == project.id }
        val comments = before.comments.filterKeys { id -> tasks.any { it.id == id } }
        space.changeLater(Step("DELETE", "/projects/${project.id}", name = project.name) { it.withoutProject(project.id) }, "“${project.name}” deleted", onUndone) { data ->
            if (data.projects.any { it.id == project.id }) data
            else data.copy(
                projects = data.projects.toMutableList().apply { add(before.projects.indexOfFirst { it.id == project.id }.coerceIn(0, size), project) },
                sections = data.sections + sections, tasks = data.tasks + tasks, comments = data.comments + comments,
            )
        }
    }

    fun reorderProjects(ids: List<String>) = space.change("POST", "/projects/reorder", jsonOf("ids" to ids)) { data ->
        val places = ids.withIndex().associate { (i, id) -> id to i.toDouble() }
        data.copy(projects = data.projects.map { project -> places[project.id]?.let { project.copy(position = it) } ?: project })
    }

    /** Remove someone from a project, or leave it. */
    fun removeMember(project: Project, memberId: String) = space.change("DELETE", "/projects/${project.id}/members/$memberId") { data ->
        if (memberId == data.user?.id) return@change data.withoutProject(project.id)
        val left = data.copy(members = data.members + (project.id to data.membersOf(project.id).filter { it.id != memberId }))
        left.mapTasks { task ->
            if (task.projectId != project.id) return@mapTasks task
            val next = if (task.assigneeId != memberId) task.assigneeId else task.turns.takeIf { it.isNotEmpty() }?.let { it[(it.indexOf(memberId) + 1) % it.size] }
            task.copy(assigneeId = next, turns = left.keepMembers(task.turns, project.id))
        }
    }

    /** Change the look for everyone, or only for this user. A new picture comes along. */
    fun setLook(project: Project, look: Look?, onlyMe: Boolean, picture: ByteArray? = null) {
        fun save(method: String, path: String, input: JsonObject?, change: (Project) -> Project) =
            space.change(method, "/projects/${project.id}/$path", input, "the look of ${project.name}") { data -> data.copy(projects = data.projects.map { if (it.id == project.id) change(it) else it }) }
        fun input(look: Look?, picture: ByteArray?) = jsonOf("look" to look) + if (picture != null) jsonOf("data" to Base64.getEncoder().encodeToString(picture)) else JsonObject(emptyMap())
        fun saveShared(look: Look?, picture: ByteArray? = null) = save("PUT", "look", input(look, picture)) { it.withSharedLook(look) }
        fun saveOwn(look: Look?, picture: ByteArray? = null) = save("PUT", "own-look", input(look, picture)) { it.withOwnLook(look) }
        fun dropOwn() = save("DELETE", "own-look", null) { it.withoutOwnLook() }

        val before = project.lookForAll
        val own = project.look
        // The same as the others isn't a look of their own.
        if (!onlyMe) saveShared(look, picture) else if (look == before) dropOwn() else saveOwn(look, picture)
        // The server only keeps the pictures in use, so those can't come back.
        // Their own picture becomes that of everyone, and would go with it.
        val lost = (project.ownLook && own?.image != null && (!onlyMe || own.image != look?.image)) || (!onlyMe && before?.image != null && before.image != look?.image)
        if (lost) return tell("Look saved")
        tell("Look saved") {
            if (!onlyMe) saveShared(before)
            if (project.ownLook) saveOwn(own) else if (onlyMe) dropOwn()
        }
    }

    fun addSection(projectId: String, name: String) {
        val id = newId()
        space.change("POST", "/projects/$projectId/sections", jsonOf("id" to id, "name" to name), name) { data ->
            data.copy(sections = data.sections + Section(id, projectId, name, data.allSectionsOf(projectId).last { it.position }))
        }
    }

    fun renameSection(section: Section, name: String) = space.change("PATCH", "/sections/${section.id}", jsonOf("name" to name), name) { data ->
        data.copy(sections = data.sections.map { if (it.id == section.id) it.copy(name = name) else it })
    }

    fun reorderSections(projectId: String, ids: List<String>) = space.change("POST", "/projects/$projectId/sections/reorder", jsonOf("ids" to ids)) { data ->
        data.copy(sections = data.sections.map { if (it.projectId == projectId && it.id in ids) it.copy(position = ids.indexOf(it.id).toDouble()) else it })
    }

    fun archiveSection(section: Section, archived: Boolean) = space.change("PATCH", "/sections/${section.id}", jsonOf("archived" to archived), section.name) { data ->
        data.copy(sections = data.sections.map { if (it.id == section.id) it.copy(archived = archived) else it })
    }

    fun deleteSection(section: Section) = space.change("DELETE", "/sections/${section.id}") { data ->
        data.copy(sections = data.sections.filter { it.id != section.id }, tasks = data.tasks.filter { it.sectionId != section.id })
    }

    // Labels.

    /** Change the settings of a label, and its name when it had a [previous] one. */
    fun saveLabel(label: Label, previous: String? = null) = space.change("PUT", "/labels", (json.encodeToJsonElement(label) as JsonObject) + (if (previous != null) jsonOf("previous" to previous) else JsonObject(emptyMap())), "@${label.name}") { data ->
        val saved = data.copy(labels = data.labels.filter { it.name != label.name && it.name != previous } + label)
        if (previous == null || previous == label.name) saved
        else saved.mapTasks { task -> if (previous in task.labels) task.copy(labels = task.labels.map { if (it == previous) label.name else it }.distinct().sorted()) else task }
    }

    fun deleteLabel(name: String) {
        space.change("DELETE", "/labels", jsonOf("name" to name)) { data ->
            data.copy(labels = data.labels.filter { it.name != name }).mapTasks { if (name in it.labels) it.copy(labels = it.labels - name) else it }
        }
        tell("Label deleted")
    }

    // The account.

    fun updateSettings(vararg input: Pair<String, Any?>) = updateSettings(jsonOf(*input))
    fun updateSettings(input: JsonObject) = space.change("PATCH", "/me", jsonOf("settings" to input), "your settings") { data ->
        data.copy(user = data.user?.let { it.copy(settings = it.settings + input) })
    }

    /** Let the server know where someone is, for reminders. Others keep what they know for zones without a name. */
    fun shareTimezone() {
        val zone = java.util.TimeZone.getDefault().id
        if (state.data.user != null && '/' in zone && zone != state.settings.timezone) updateSettings("timezone" to zone)
    }

    fun changeView(page: Page, view: View, project: Project? = null) {
        val changes = changesOf(page, view)
        if (project != null) update(project, jsonOf("view" to changes))
        else updateSettings("views" to JsonObject(state.settings.views + (page.key to changes)))
    }

    fun readNotices(notices: List<Notice>) {
        if (notices.isEmpty()) return
        // The server takes this many at once.
        space.change("POST", "/notices/read", jsonOf("ids" to notices.map { it.id }.take(200))) { data -> data.copy(unread = without(data.unread, notices.map { it.taskId ?: it.projectId })) }
    }

    /** Whoever opens a task knows about it. */
    fun readNoticesOf(taskId: String) = space.change("POST", "/notices/read", jsonOf("task_id" to taskId)) { it.copy(unread = it.unread - setOf(taskId)) }

    fun readAllNotices(latest: Notice) = space.change("POST", "/notices/read", jsonOf("until" to latest.id)) { it.copy(unread = emptyList()) }

    // Templates.

    private fun saveStep(template: Template) = Step("PUT", "/templates/${template.id}", jsonOf("name" to template.name, "data" to template.data), template.name) { data ->
        data.copy(templates = (data.templates.filter { it.id != template.id } + template).sortedBy { it.name.lowercase() })
    }
    private fun deleteStep(id: String) = Step("DELETE", "/templates/$id") { data -> data.copy(templates = data.templates.filter { it.id != id }) }

    /** Save a new template, or over the one with this ID. Returns whether that is possible. */
    fun saveTemplate(name: String, template: TemplateData, id: String? = null): Boolean {
        val previous = data.templates.find { it.id == id }
        fun sizeOf(template: TemplateData) = json.encodeToString(template).toByteArray().size
        val size = sizeOf(template)
        // What the server takes, see templates.rs.
        val problem = when {
            template.tasks.size > 2000 || size > 500_000 -> "This is too much for a template"
            size + data.templates.filter { it.id != id }.sumOf { sizeOf(it.data) } > 2_000_000 -> "There is no room for more templates, delete one first"
            else -> null
        }
        if (problem != null) {
            tell(problem)
            return false
        }
        val saved = Template(previous?.id ?: newId(), name, template)
        space.change(listOf(saveStep(saved)))
        tell("Template “$name” ${if (previous != null) "updated" else "saved"}") { space.change(listOf(if (previous != null) saveStep(previous) else deleteStep(saved.id))) }
        return true
    }

    fun deleteTemplate(template: Template) {
        space.change(listOf(deleteStep(template.id)))
        tell("Template deleted") { space.change(listOf(saveStep(template))) }
    }

    /** Add what is in a template, to a project or as a new one with a [name], which can be there for [editing] the template with that ID. Returns the project it ends up in, and what was added. */
    fun useTemplate(template: TemplateData, day: String, name: String? = null, projectId: String? = null, quiet: Boolean = false, editing: String? = null): Pair<String, List<JsonObject>> {
        val created = if (name == null) null else Project(newId(), name = name, color = template.color, layout = template.layout, look = template.look?.let { Look(it.tint, it.header, emoji = it.emoji) })
        val target = created?.id ?: projectId!!
        // Join sections that are there already.
        val existing = if (created != null) emptyList() else data.sectionsOf(target)
        val added = mutableListOf<Section>()
        val sections = template.sections.map { title -> existing.find { it.name.equals(title, ignoreCase = true) }?.id ?: newId().also { added += Section(it, target, title) } }
        val people = if (created == null && state.isShared(target)) state.membersOf(target).map { it.id } else emptyList()
        val inputs = expand(template, day, target, sections, people, ::newId)
        val project = created?.copy(editing = editing?.let { Editing(it, day, givenTo(template, inputs)) })
        val at = System.currentTimeMillis()
        val body = jsonOf(
            "project" to project?.let { jsonOf("id" to it.id, "name" to it.name, "color" to it.color, "layout" to it.layout) + (if (it.look != null) jsonOf("look" to it.look) else JsonObject(emptyMap())) + (if (it.editing != null) jsonOf("editing" to json.encodeToJsonElement(Editing.serializer(), it.editing)) else JsonObject(emptyMap())) },
            "project_id" to target, "sections" to added.map { jsonOf("id" to it.id, "name" to it.name) }, "tasks" to inputs.map { JsonObject(it - "project_id") + jsonOf("at" to at) },
        )
        space.change("POST", "/templates/use", body, name ?: template.tasks.firstOrNull()?.content) { data ->
            val start = data.allSectionsOf(target).last { it.position }
            (if (project != null) data.addingProject(project) else data)
                .let { it.copy(sections = it.sections + added.mapIndexed { i, section -> section.copy(position = start + i) }) }.adding(inputs, at)
        }
        if (!quiet) tell(if (project != null) "“${project.name}” created" else if (inputs.size == 1) "Task added" else "${inputs.size} tasks added") {
            if (project != null) delete(project)
            else space.change(
                inputs.filter { it["parent_id"] == null }.map { input -> input["id"].text!!.let { id -> Step("DELETE", "/tasks/$id") { it.removing(id) } } } +
                    added.map { section -> Step("DELETE", "/sections/${section.id}") { data -> data.copy(sections = data.sections.filter { it.id != section.id }) } },
            )
        }
        return target to inputs
    }

    private companion object {
        val SCHEDULE = setOf("due_date", "due_time", "recurrence")
        val WAIT = setOf("wait_until", "waits_for")
        val PLACE = setOf("project_id", "section_id", "parent_id", "assignee_id", "turns", "waits_for")
    }
}
