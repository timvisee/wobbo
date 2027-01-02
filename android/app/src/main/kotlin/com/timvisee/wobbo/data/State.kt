// Ways to look things up in the state, see `web/src/lib/store.svelte.ts`. It holds
// everything the user can see, so that most of the app works without the server.

package com.timvisee.wobbo.data

import com.timvisee.wobbo.core.*

fun Data.task(id: String?): Task? = if (id == null) null else tasks.find { it.id == id }
fun Data.project(id: String?): Project? = if (id == null) null else projects.find { it.id == id }
fun Data.membersOf(projectId: String): List<Member> = members[projectId].orEmpty()
fun Data.person(projectId: String, id: String?): Member? = membersOf(projectId).find { it.id == id }
fun Data.sectionsOf(projectId: String): List<Section> = allSectionsOf(projectId).filter { !it.archived }
/** Also those that are archived. */
fun Data.allSectionsOf(projectId: String): List<Section> = sections.filter { it.projectId == projectId }.sortedBy { it.position }
val Data.inbox: Project? get() = projects.find { it.isInbox }

/** Everything below a task, parents first. */
fun Data.descendantsOf(id: String): List<Task> {
    if (tasks.none { it.parentId == id }) return emptyList()
    val children = tasks.filter { it.parentId != null }.sortedBy { it.position }.groupBy { it.parentId }
    fun below(id: String, level: Int): List<Task> = if (level > MAX_LEVELS * 2) emptyList() else children[id].orEmpty().flatMap { listOf(it) + below(it.id, level + 1) }
    return below(id, 0)
}

/** What a task is part of, starting at the top. */
fun Data.ancestorsOf(task: Task): List<Task> = generateSequence(task(task.parentId)) { task(it.parentId) }.take(MAX_LEVELS * 2).toList().reversed()

/** The state on a day, with what follows from it. */
class State(val data: Data, val today: String, /** Projects that are only there to change a template, for a server that doesn't say so. */ val drafts: Set<String> = emptySet()) {
    val user get() = data.user
    val me: String get() = data.user?.id ?: ""
    val settings: Settings by lazy { settingsOf(data.user) }
    val accent: String get() = settings.accent ?: data.server.accent
    fun uses(feature: Feature) = data.user.uses(feature)

    private val tasksById by lazy { data.tasks.associateBy { it.id } }
    private val projectsById by lazy { data.projects.associateBy { it.id } }
    fun task(id: String?): Task? = tasksById[id]
    /** One that a text has a link to, which can be completed. */
    fun mentioned(id: String): Task? = task(id) ?: data.mentioned.find { it.id == id }?.let { Task(id = id, projectId = "", content = it.content, completedAt = 1) }
    fun project(id: String?): Project? = projectsById[id]
    fun membersOf(projectId: String) = data.membersOf(projectId)
    fun isShared(projectId: String) = membersOf(projectId).size > 1

    val activeProjects: List<Project> by lazy { data.projects.filter { !it.archived }.sortedWith(compareByDescending<Project> { it.isInbox }.thenBy { it.position }) }
    private val subtasks by lazy { data.tasks.filter { it.parentId != null }.sortedWith(byPosition).groupBy { it.parentId!! } }
    fun subtasksOf(id: String): List<Task> = subtasks[id].orEmpty()
    fun descendantsOf(id: String): List<Task> = subtasksOf(id).flatMap { listOf(it) + descendantsOf(it.id) }

    private val archivedSections by lazy { data.sections.filter { it.archived }.map { it.id }.toSet() }
    /** Whether it's in an archived section. */
    fun isPutAway(task: Task) = task.sectionId in archivedSections

    /** Open tasks outside of archived projects and sections, and those of a template that is being changed. */
    val open: List<Task> by lazy {
        val archived = data.projects.filter { it.archived || it.editing != null }.map { it.id }.toSet() + drafts
        data.tasks.filter { !it.isDone && it.projectId !in archived && !isPutAway(it) }
    }

    /** The open task that one waits for, if it can be seen. */
    fun blockerOf(task: Task): Task? = task(task.waitsFor)?.takeIf { !it.isDone }
    /** Whether it waits for a task in a project of others. */
    fun waitsElsewhere(task: Task) = task.waitsFor != null && task.waitsFor in data.waitsElsewhere
    /** Until when a task waits, in words. */
    fun waitText(task: Task) = formatWait(task.waitUntil, task.waitsFor, today, waitsElsewhere(task)) { blockerOf(task)?.content }

    private fun waits(task: Task) = !task.isDone && ((task.waitUntil ?: "") > today || blockerOf(task) != null || waitsElsewhere(task))
    private val waiting: Set<String> by lazy {
        if (data.tasks.none { it.waitUntil != null || it.waitsFor != null }) emptySet()
        else data.tasks.filter { task -> generateSequence(task) { task(it.parentId) }.take(MAX_LEVELS * 2).any(::waits) }.map { it.id }.toSet()
    }

    /** Whether a task, or one that it is part of, has to wait for a day or for another task. */
    fun isWaiting(task: Task) = task.id in waiting

    /** With a reason of its own, so not because it's part of one. */
    val waitingTasks: List<Task> by lazy { open.filter(::waits) }
    private val held by lazy { data.tasks.filter { it.waitsFor != null && !it.isDone }.groupBy { it.waitsFor!! } }

    /** Open tasks that can start once another is done. */
    fun waitingFor(id: String): List<Task> = held[id].orEmpty()

    /** What can be done now. */
    val available: List<Task> by lazy { if (waiting.isEmpty()) open else open.filter { !isWaiting(it) } }

    val labels: List<String> by lazy { (data.labels.map { it.name } + open.flatMap { it.labels }).distinct().sortedWith(natural) }
    fun label(name: String): Label? = data.labels.find { it.name == name }

    /** Tells people apart by color. Everyone keeps the same one as long as it's free, starting with who came first. */
    private val personColors: Map<String, Int> by lazy {
        val used = HashSet<Int>()
        data.members.values.flatten().map { it.id }.distinct().sorted().associateWith { id ->
            var color = usualColor(id)
            if (used.size == 10) used.clear()
            while (color in used) color = (color + 1) % 10
            used += color
            color
        }
    }

    /** The end of an ID is random, the start is a timestamp. */
    private fun usualColor(id: String) = (id.takeLast(4).toIntOrNull(16) ?: 0) % 10
    fun personColor(id: String): Int = personColors[id] ?: usualColor(id)

    /** Open tasks that count for a project in the menu. */
    private val counts by lazy { available.filter { it.parentId == null }.groupingBy { it.projectId }.eachCount() }
    fun countOf(projectId: String): Int = counts[projectId] ?: 0

    fun viewOf(page: Page, project: Project? = null): View = complete(page, if (project != null) project.view else settings.views[page.key])
    fun groupsOf(tasks: List<Task>, view: View, project: Project? = null, all: Boolean = false): List<TaskGroup> =
        groupTasks(tasks.sortedWith(comparatorOf(view.sort)), view.group, today, project?.let { membersOf(it.id) }.orEmpty(), activeProjects, all)

    /** Tasks for a page that can leave out those of others. */
    fun forPage(page: Page, tasks: List<Task>): List<Task> = if (viewOf(page).others) tasks else tasks.filter { !isForOther(it, me) }

    /** What typed text can refer to. */
    fun context(projectId: String?, subtask: Boolean = false, now: String? = localTime(), ignored: List<Span> = emptyList(), self: Task? = null, refs: List<Task> = emptyList(), link: ((Task) -> String)? = null) = Context(
        today, now, if (subtask) emptyList() else activeProjects, if (subtask) emptyList() else data.sections.filter { !it.archived }, ::membersOf, projectId,
        uses(Feature.Waiting), uses(Feature.Chores), ignored,
        { (open + data.tasks.filter { !it.isDone && it.projectId == projectId }).filter { it.id != self?.id }.distinctBy { it.id } },
        refs, link,
        if (self == null) ({ true }) else lazy { waitable(data.tasks, self) }.let { can -> { id -> task(id)?.let(can.value) == true } },
    )

    /** Tasks to refer to. */
    fun suggestTasks(text: String, projectId: String, self: String? = null): Suggested = search(open.filter { it.id != self }, text, projectId)

    /** What one waits for doesn't change while typing, and going through all tasks takes a while. */
    private var waitOptions: Pair<List<String?>, List<Task>>? = null

    /** Tasks that one can wait for. A new one doesn't have an ID yet. */
    fun suggestWaits(text: String, projectId: String, self: String? = null, parent: String? = null): Suggested {
        val key = listOf(projectId, self, parent)
        val options = waitOptions?.takeIf { it.first == key }?.second ?: run {
            val can = waitable(data.tasks, task(self) ?: Task(id = "", projectId = projectId, content = "", parentId = parent))
            // Those of an archived project only within that.
            val shown = open.mapTo(HashSet()) { it.id }
            data.tasks.filter { (it.id in shown || it.projectId == projectId) && can(it) }.also { waitOptions = key to it }
        }
        return search(options, text, projectId)
    }

    /** First those in the same project, and then those that start with the text. */
    private fun search(tasks: List<Task>, text: String, projectId: String): Suggested {
        val whole = fold(text).trim()
        val words = whole.split(' ').filter { it.isNotEmpty() }
        val groups = List(4) { mutableListOf<Task>() }
        for (task in tasks) {
            val name = nameToFind(task.content)
            if (words.all { it in name }) groups[(if (task.projectId == projectId) 0 else 2) + if (name.startsWith(whole)) 0 else 1] += task
        }
        val found = mutableListOf<Task>()
        for (group in groups) if (found.size < MOST) found += group.sortedWith(byPosition).take(MOST - found.size)
        return Suggested(found, groups.sumOf { it.size } - found.size)
    }
}

class Suggested(val tasks: List<Task>, /** How many were left out. */ val more: Int)

/** Nobody looks through more than this. */
private const val MOST = 100

/** Names to compare with, by the text that they are from. There can be tens of thousands, at every letter. */
private val folded = java.util.concurrent.ConcurrentHashMap<String, String>()
private fun nameToFind(content: String): String {
    if (folded.size > 50_000) folded.clear()
    return folded.getOrPut(content) { fold(plainOf(content)) }
}
