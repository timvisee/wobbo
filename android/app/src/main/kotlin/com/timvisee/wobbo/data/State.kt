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
class State(val data: Data, val today: String, /** Projects that are only there to change a template. */ val drafts: Set<String> = emptySet()) {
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
        val archived = data.projects.filter { it.archived }.map { it.id }.toSet() + drafts
        data.tasks.filter { !it.isDone && it.projectId !in archived && !isPutAway(it) }
    }

    private fun waits(task: Task) = !task.isDone && ((task.waitUntil ?: "") > today || task(task.waitsFor)?.isDone == false)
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
        { id -> self == null || waitCandidates(data.tasks, self).any { it.id == id } },
    )

    /** Tasks to refer to, starting with those in the same project. */
    fun suggestTasks(text: String, projectId: String, self: String? = null): List<Task> =
        matching(open.filter { it.id != self }, text).sortedWith(compareBy<Task> { it.projectId != projectId }.then(byPosition)).take(20)

    /** Tasks that one can wait for. A new one doesn't have an ID yet. */
    fun suggestWaits(text: String, projectId: String, self: String? = null, parent: String? = null): List<Task> =
        matching(waitCandidates(data.tasks, task(self) ?: Task(id = "", projectId = projectId, content = "", parentId = parent)), text).sortedWith(byPosition).take(20)

    private fun matching(tasks: List<Task>, text: String): List<Task> {
        val words = fold(text).split(' ').filter { it.isNotEmpty() }
        return tasks.filter { task -> fold(task.name).let { name -> words.all { it in name } } }
    }
}
