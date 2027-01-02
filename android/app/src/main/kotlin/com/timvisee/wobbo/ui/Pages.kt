// The pages with tasks from everywhere: today, upcoming, and those for labels and such.

package com.timvisee.wobbo.ui

import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.State
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.net.URLEncoder

// How to show tasks.

@Composable
fun ViewButton(page: Page, project: Project? = null) {
    val ui = ui
    val changed = changesOf(page, state.viewOf(page, project)).isNotEmpty()
    Box {
        IconButton(Symbol.Settings, "View") { ui.viewSheet(page, project?.id) }
        if (changed) Dot(tones.accent, 8.dp, Modifier.align(Alignment.TopEnd).offset((-9).dp, 10.dp))
    }
}

private fun Ui.viewSheet(page: Page, projectId: String?) = sheet("View") { close ->
    val state = state
    val project = state.project(projectId)
    if (projectId != null && project == null) return@sheet close()
    val view = state.viewOf(page, project)
    /** From what it is by then, as other choices can have been made since. */
    fun change(next: (View) -> View) = actions.changeView(page, next(current.viewOf(page, current.project(projectId))), project)
    Column(Modifier.padding(sheetPadding).padding(bottom = 14.dp)) {
        if (project != null) LayoutPicker(project.layout, Modifier.padding(bottom = 8.dp)) { actions.update(project, jsonOf("layout" to it)) }
        Select("Sort by", page.sorts.map { it to it.title }, view.sort) { change { now -> now.copy(sort = it) } }
        if (page.groups.isNotEmpty()) Select("Group by", page.groups.map { it to it.title }, view.group) { change { now -> now.copy(group = it) } }
        if (page != Page.Waiting && (state.uses(Feature.Waiting) || view.waiting || state.waitingTasks.isNotEmpty())) Toggle("Show waiting tasks", checked = view.waiting) { change { now -> now.copy(waiting = it) } }
        // Not a question when there is nobody else.
        if ((page == Page.Today || page == Page.Upcoming) && (!view.others || state.data.projects.any { state.isShared(it.id) })) Toggle("Show tasks of others", checked = view.others) { change { now -> now.copy(others = it) } }
        if (project != null) {
            Toggle("Show completed tasks", checked = view.completed) { change { now -> now.copy(completed = it) } }
            if (view.completed) Select("Completed", listOf("section" to "In their section", "below" to "Below everything"), state.settings.completedIn) { actions.updateSettings("completed_in" to it) }
        }
        if (changesOf(page, view).isNotEmpty()) TextLink("Back to the usual view") { change { page.usual } }
    }
}

@Composable
fun LayoutPicker(value: String, modifier: Modifier = Modifier, onPick: (String) -> Unit) = Choices(listOf("list" to "List", "board" to "Board"), value, modifier, onPick)

/** Mentions tasks that are left out, so that those are never a surprise. */
fun LazyListScope.waitingHint(count: Int, page: Page, project: Project? = null, /** Left out for being assigned to someone else. */ others: Int = 0) {
    if (count > 0) item("waiting") { WaitingHint(count, page, project, Modifier.padding(horizontal = 14.dp)) }
    if (others > 0) item("others") { Hint("$others for others", Symbol.Users, Modifier.padding(horizontal = 14.dp)) { actions.changeView(page, current.viewOf(page).copy(others = true)) } }
}

@Composable
fun WaitingHint(count: Int, page: Page, project: Project? = null, modifier: Modifier = Modifier) {
    Hint("$count waiting", Symbol.Wait, modifier) { actions.changeView(page, current.viewOf(page, project).copy(waiting = true), project) }
}

@Composable
private fun Hint(text: String, icon: Symbol, modifier: Modifier, show: Ui.() -> Unit) {
    val ui = ui
    Row(modifier.clip(shapes.small).clickable(role = Role.Button) { ui.show() }.padding(8.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
        Icon(icon, tones.muted, 16.dp)
        Small(text)
    }
}

/** The name of a group of tasks. */
@Composable
fun GroupHeader(title: String, count: Int = 0, about: String = "", content: @Composable RowScope.() -> Unit = {}) = FlowRow(
    // With large text, buttons go below the name.
    Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 16.dp).heightIn(min = 40.dp), itemVerticalAlignment = Alignment.CenterVertically,
    verticalArrangement = Arrangement.Center,
) {
    Heading(title, Modifier.weight(1f), about.ifEmpty { if (count > 0) "$count" else "" })
    Row(verticalAlignment = Alignment.CenterVertically, content = content)
}

/** Tasks from several projects, in the groups that someone chose. */
@Composable
fun groupsFor(tasks: List<Task>, view: View): List<Group> {
    val state = state
    return remember(tasks, view, state) {
        state.groupsOf(tasks, view).map { group ->
            Group(
                "group:${group.key}", group.tasks, showProject = view.group != GroupBy.Project, hideDate = group.key == "today",
                header = if (group.title.isEmpty()) null else { { GroupHeader(group.title, group.tasks.size) } },
            )
        }
    }
}

// Today.

/** What is due today, in the chosen order if there is one. Flexible tasks only when they were chosen. */
fun State.todaysTasks(from: List<Task> = available, chosen: Set<String> = emptySet()): List<Task> {
    val ids = plannedOrder
    val picked = ids.orEmpty().toSet() + chosen
    val tasks = from.filter { if (it.isFlexible) it.id in picked && isGoodTime(it, today) else it.dueDate == today }.sortedWith(byDate)
    return if (ids != null) arrange(tasks, ids) else tasks
}
val State.plannedOrder: List<String>? get() = settings.planned?.takeIf { it.date == today }?.ids
val State.toPlan: List<ToPlan> get() = toPlan(available, today, me, data.projects.filter { it.ownerId == me }.map { it.id }.toSet())

/** What is on the page of today, and in the widget. */
class TodayLists(state: State, view: View = state.viewOf(Page.Today)) {
    private val today = state.today
    private val everyones = state.open.filter { (it.dueDate != null && it.dueDate <= today) || isGoodTime(it, today) }
    val all = state.forPage(Page.Today, everyones)
    /** How many are left out. */
    val others = everyones.size - all.size
    val shown = if (view.waiting) all else all.filter { !state.isWaiting(it) }
    val overdue = shown.filter { isOverdue(it, today) }.sortedWith(comparatorOf(view.sort))
    // By date is the usual way, which includes the order that was planned.
    val now = state.todaysTasks(shown).let { if (view.sort == Sort.Date) it else it.sortedWith(comparatorOf(view.sort)) }
    val good = now.map { it.id }.toSet().let { ids -> shown.filter { isGoodTime(it, today) && it.id !in ids }.sortedWith(byRipeness(today)) }
    /** The first day after today that has something, for when today is done. */
    val next = if (shown.isNotEmpty()) emptyList() else state.forPage(Page.Today, state.available).filter { it.dueDate != null && it.dueDate > today && !isGoodTime(it, today) }.sortedWith(byDate)
        .let { ahead -> ahead.takeWhile { it.dueDate == ahead[0].dueDate } }
}

@Composable
fun TodayPage() {
    val ui = ui
    val state = state
    val today = state.today
    val view = state.viewOf(Page.Today)
    val lists = remember(state, view) { TodayLists(state, view) }
    val list = rememberLazyListState()
    val groups = buildList {
        if (view.group != GroupBy.Date) addAll(groupsFor((lists.overdue + lists.now).sortedWith(comparatorOf(view.sort)), view))
        else {
            if (lists.overdue.isNotEmpty()) add(Group("overdue", lists.overdue, true, most = 10, header = { OverdueHeader(lists.overdue) }))
            add(Group("today", lists.now, true, true, header = if (lists.overdue.isNotEmpty()) { { GroupHeader("Today", lists.now.size) } } else null))
        }
        if (lists.good.isNotEmpty()) add(Group("good", lists.good, true, header = { GroupHeader("Good time for", about = "whenever it suits you") }))
    }
    val shown = rememberGroups(list, groups, view.waiting)
    val starting = state.isStarting
    LaunchedEffect(lists.all.isNotEmpty()) { if (lists.all.isNotEmpty() && starting) ui.prefs.edit().putBoolean("begun", true).apply() }
    val suggests = remember(state) { state.uses(Feature.Plan) && state.settings.planHint && state.plannedOrder == null && state.settings.planLater != today && worthPlanning(state.toPlan) }
    PageFrame("Today", subtitle = format(today, "EEEEdMMMM"), list = list, actions = {
        if (state.uses(Feature.Plan)) IconButton(Symbol.Sun, "Plan my day") { ui.open("/plan") }
        ViewButton(Page.Today)
    }) {
        if (suggests) item("suggest") {
            Row(Modifier.animateItem().padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().clip(shapes.medium).background(tones.accentSoft).clickable(role = Role.Button) { ui.open("/plan") }.padding(start = 14.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                Icon(Symbol.Sun, tones.accent, 21.dp)
                Text("Take a minute to plan your day", Modifier.weight(1f))
                IconButton(Symbol.Close, "Not today", size = 17.dp) { ui.actions.updateSettings("plan_later" to today) }
            }
        }
        groups(shown)
        waitingHint(lists.all.size - lists.shown.size, Page.Today, others = lists.others)
        if (lists.all.isNotEmpty() || !starting || ui.prefs.getBoolean("begun", false)) item("done") { DayDone(lists.shown.isEmpty(), lists.next) }
        if (starting) item("start") { GettingStarted() }
    }
}

@Composable
fun OverdueHeader(tasks: List<Task>) {
    val ui = ui
    val state = state
    val mine = tasks.filter { !isForOther(it, state.me) }
    // Others planned theirs, so leave those alone unless there is nothing else.
    val moving = mine.ifEmpty { tasks }
    val whose = if (mine.isEmpty()) "theirs " else if (mine.size < tasks.size) "yours " else ""
    GroupHeader("Overdue", tasks.size) {
        TextLink("Move ${whose}to today") { ui.actions.update(moving, "moved to today") { jsonOf("due_date" to state.today) } }
        TextLink("Other day") {
            val note = if (whose.isEmpty()) null else if (mine.isEmpty()) "These are assigned to others." else if (mine.size == 1) "Only for the one that is yours." else "Only for the ${mine.size} that are yours."
            ui.pickDate(Schedule(), note = note) { change -> ui.reschedule(moving.map { it.id }, change) }
        }
    }
}

@Serializable
data class Stats(val total: Int = 0, val recent: List<Recent> = emptyList()) {
    @Serializable
    data class Recent(val at: Long = 0, val projectId: String? = null)
}

/** Something from the server that isn't part of the state. Loads again when anything changes. */
@Composable
fun <T : Any> loaded(path: String, type: kotlinx.serialization.KSerializer<T>, wait: Long = 0, quiet: Boolean = false): kotlin.Pair<T?, Boolean> {
    val ui = ui
    val connection by ui.space.connection.collectAsState()
    @Suppress("UNCHECKED_CAST")
    var value by remember(path) { mutableStateOf(ui.loaded[path] as T?) }
    var missing by remember(path) { mutableStateOf(false) }
    LaunchedEffect(path, connection.loads, connection.online, connection.waiting) {
        if (value == null) ui.space.remembered(path, type)?.let { value = it }
        delay(wait)
        val result = ui.space.load(path, type, quiet = quiet)
        if (result != null) {
            value = result
            ui.loaded[path] = result
        }
        missing = value == null
    }
    return value to missing
}

/** What was completed today, and what is next once nothing is left. */
@Composable
private fun DayDone(finished: Boolean, next: List<Task>) {
    val ui = ui
    val state = state
    val (stats) = loaded("/stats?days=2", Stats.serializer(), 200)
    val done = stats?.recent.orEmpty().count { localDate(it.at) == state.today }
    val goal = state.settings.goal
    if (finished) Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Empty(
            "You’re done for today", if (done > 0) "You completed ${plural(done, "task")}. Enjoy the rest of your day." else "Enjoy the rest of your day, or get ahead with something from Upcoming.", if (done > 0) Mood.Happy else Mood.Calm,
        )
        if (next.isNotEmpty()) Row(Modifier.padding(horizontal = 24.dp).clip(shapes.medium).clickable { ui.open("/upcoming") }.border(1.dp, tones.line, shapes.medium).padding(14.dp, 11.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
            Small(formatDate(next[0].dueDate!!, state.today))
            Text(next[0].name, Modifier.weight(1f, false), style = type.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (next.size > 1) Small("and ${next.size - 1} more")
        }
    } else if (done > 0) Row(Modifier.padding(horizontal = 14.dp, vertical = 6.dp).clip(shapes.small).clickable { ui.open("/completed") }.padding(8.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
        Icon(Symbol.Check, tones.accent, 16.dp)
        Small(if (goal > 0 && done < goal) "$done of $goal completed today" else "$done completed today")
    }
}

/** For someone who is new, during a week or until they hide it. */
val State.isStarting get() = (user?.createdAt ?: 0) > System.currentTimeMillis() - 7 * 86_400_000L && data.user?.settings?.get("started").toString() != "true"

@Composable
private fun GettingStarted() {
    val ui = ui
    val state = state
    class Step(val name: String, val icon: Symbol, val done: Boolean, val title: String, val text: String, val run: () -> Unit)
    var finished by remember { mutableStateOf(ui.prefs.getStringSet("steps", emptySet()).orEmpty().toSet()) }
    fun finish(name: String) {
        if (name in finished) return
        finished = finished + name
        ui.prefs.edit().putStringSet("steps", finished).apply()
    }
    // Not what others wrote down in a shared project.
    val hasTask = state.open.any { it.createdBy == state.me }
    val own = state.data.projects.any { !it.isInbox && it.ownerId == state.me }
    val shared = state.data.projects.find { !it.isInbox && !it.archived && it.ownerId != state.me }
    val admin = state.user?.isAdmin == true
    // These stay done when what someone tried is gone again.
    LaunchedEffect(hasTask, own) {
        if (hasTask) finish("task")
        if (own) finish("project")
    }
    val steps = listOfNotNull(
        if (admin) Step("setup", Symbol.Settings, "setup" in finished, "Set up your server", "Its name, who can join, and a check of HTTPS, email and backups") { finish("setup"); ui.web("/setup") } else null,
        shared?.let { project ->
            val by = state.membersOf(project.id).find { it.id == project.ownerId }?.name ?: "Someone"
            Step("open", Symbol.Users, "open" in finished, "Open ${project.name}", "$by shares it with you, and changes show up for everyone in it") { finish("open"); ui.openProject(project.id) }
        },
        Step("task", Symbol.Edit, hasTask || "task" in finished, "Write down something to do", "Dates work as you say them, like “call mom tomorrow 17:00”") { ui.addTask() },
        Step("project", Symbol.List, own || "project" in finished, "Give a bigger plan its own list", "For your home, a trip or work${if (state.uses(Feature.Templates)) ", empty or from a template" else ""}") { ui.editProject() },
        Step("import", Symbol.Upload, "import" in finished, "Bring your tasks along", "Import them from another app, on the website") { finish("import"); ui.web("/settings/data") },
        if (admin) Step("invite", Symbol.Share, state.data.members.values.any { it.size > 1 }, "Invite your family or team", "They get an account of their own, and you choose what to share") { ui.web("/admin/people") } else null,
    )
    val left = steps.count { !it.done }
    Column(Modifier.padding(16.dp).fillMaxWidth().clip(shapes.large).background(tones.row).padding(vertical = 10.dp)) {
        Row(Modifier.padding(start = 14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Mascot(if (left > 0) Mood.Hello else Mood.Happy, 56.dp)
            Column(Modifier.weight(1f)) {
                Heading("A good place to start")
                Small(if (left > 0) "A few things to try, in any order. Hide this once you know your way around." else "That’s all of them, well done!")
            }
            IconButton(Symbol.Close, "Hide these steps", size = 17.dp) { ui.actions.updateSettings("started" to true) }
        }
        for (step in steps) Item(step.title, about = step.text, lead = {
            Box(Modifier.size(36.dp).clip(shapes.small).background(if (step.done) tones.accent else tones.accentSoft), Alignment.Center) { Icon(if (step.done) Symbol.Check else step.icon, if (step.done) tones.onAccent else tones.accent) }
        }, onClick = step.run)
    }
}

// Upcoming.

@Composable
fun UpcomingPage() {
    val ui = ui
    val state = state
    val today = state.today
    val tones = tones
    val view = state.viewOf(Page.Upcoming)
    var count by rememberSaveable { mutableIntStateOf(14) }
    val days = List(count) { addDays(today, it) }
    val all = remember(state) { state.forPage(Page.Upcoming, state.open).filter { it.dueDate != null } }
    /** How many are left out. */
    val others = remember(state) { state.open.count { it.dueDate != null } } - all.size
    val dated = remember(all, view) { (if (view.waiting) all else all.filter { !state.isWaiting(it) }).sortedWith(comparatorOf(view.sort)) }
    // Flexible tasks move along with today until they're done.
    fun dayFor(task: Task) = if (task.isFlexible && task.dueDate!! < today) today else task.dueDate!!
    val byDay = remember(dated, today) { dated.groupBy(::dayFor) }
    val overdue = dated.filter { isOverdue(it, today) }
    val later = dated.filter { it.dueDate!! > days.last() }
    val groups = buildList {
        if (overdue.isNotEmpty()) add(Group("overdue", overdue, true, most = 10, header = { OverdueHeader(overdue) }, drop = { _, _, _ -> }))
        days.forEachIndexed { i, day ->
            add(Group("day:$day", byDay[day].orEmpty(), true, true, most = 10, header = {
                GroupHeader(if (i < 2) formatDate(day, today) else format(day, "EEEE"), about = format(day, if (i < 2) "EEEEdMMM" else "dMMM")) {
                    IconButton(Symbol.Plus, "Add task on ${format(day, "EEEEdMMMM")}", size = 19.dp) { ui.addTask(Defaults(dueDate = day)) }
                }
            }) { _, moved, others -> (others + moved).filter { dayFor(it) != day }.let { if (it.isNotEmpty()) ui.actions.update(it, null) { jsonOf("due_date" to day) } } })
        }
        if (later.isNotEmpty()) add(Group("later", later, true, most = 10, header = { GroupHeader("Later", later.size) }, drop = { _, _, _ -> }))
    }
    val list = rememberLazyListState()
    val shown = rememberGroups(list, groups, view.waiting)
    val scope = rememberCoroutineScope()
    val strip = rememberLazyListState()
    ToTop(list)
    /** The day that is being looked at. */
    val current by remember { derivedStateOf {
        val key = list.layoutInfo.visibleItemsInfo.firstOrNull { it.offset + it.size > 12 && (it.key as? String)?.startsWith("day:") == true }?.key as String?
        key?.substringAfter("day:")?.take(10)
    } }
    LaunchedEffect(current) { days.indexOf(current).takeIf { it in 0..13 }?.let { strip.animateScrollToItem((it - 2).coerceAtLeast(0)) } }
    Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
        TopBar("Upcoming") { ViewButton(Page.Upcoming) }
        LazyRow(Modifier.fillMaxWidth(), strip, contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            itemsIndexed(days.take(14)) { _, day ->
                val amount = byDay[day]?.size ?: 0
                val chosen = day == current
                Column(
                    Modifier.width(46.dp).clip(shapes.medium).background(if (chosen) tones.accentSoft else tones.background).clickable(role = Role.Button) { scope.launch { shown.indexOf("day:$day:head").takeIf { it >= 0 }?.let { list.animateScrollToItem(it) } } }
                        .semantics(true) { contentDescription = "${format(day, "EEEEdMMMM")}, ${if (amount > 0) plural(amount, "task") else "nothing yet"}" }.padding(vertical = 7.dp),
                    Arrangement.spacedBy(1.dp), Alignment.CenterHorizontally,
                ) {
                    val color = if (day == today) tones.accent else if (weekday(day) > 4) tones.muted else tones.text
                    Text(format(day, "EEE"), color = tones.muted, style = type.labelSmall, maxLines = 1)
                    Text("${dayOf(day)}", color = color, style = type.titleMedium, fontWeight = FontWeight.Bold)
                    Row(Modifier.height(5.dp), Arrangement.spacedBy(2.dp), Alignment.CenterVertically) { repeat(dotsFor(amount)) { Dot(tones.muted, 4.dp) } }
                }
            }
        }
        Line()
        LazyColumn(Modifier.weight(1f), list, contentPadding = PaddingValues(sides(), 0.dp, sides(), 110.dp)) {
            groups(shown)
            item("more") { Button("Show two more weeks", Modifier.padding(20.dp)) { count += 14 } }
            waitingHint(all.size - dated.size, Page.Upcoming, others = others)
        }
    }
}

// Tasks across projects, for labels and assigned tasks.

@Composable
private fun QueryPage(page: Page, title: String, tasks: List<Task>, icon: Symbol, empty: String, actions: @Composable RowScope.() -> Unit = {}) {
    val state = state
    val view = state.viewOf(page)
    val shown = remember(tasks, view, state) { if (view.waiting) tasks else tasks.filter { !state.isWaiting(it) } }
    val list = rememberLazyListState()
    val groups = rememberGroups(list, groupsFor(shown, view), view.waiting)
    PageFrame(title, list = list, actions = { ViewButton(page); actions() }) {
        groups(groups)
        waitingHint(tasks.size - shown.size, page)
        if (tasks.isEmpty()) item("empty") { Empty(when (page) { Page.Waiting -> "Nothing is waiting"; Page.Assigned -> "Nothing assigned to you"; else -> "Nothing here" }, empty, icon = icon) }
    }
}

@Composable
fun AssignedPage() = state.let { state -> QueryPage(Page.Assigned, "Assigned to me", state.open.filter { it.assigneeId == state.me }, Symbol.User, "Tasks that others give you in shared projects show up here.") }

@Composable
fun WaitingPage() = QueryPage(Page.Waiting, "Waiting", state.waitingTasks, Symbol.Wait, "Hide a task until a day or until another task is done, and find it here meanwhile.")

@Composable
fun LabelPage(name: String) {
    val ui = ui
    QueryPage(Page.Label, "@$name", state.open.filter { name in it.labels }, Symbol.Label, "Add @$name to a task to see it here.") { IconButton(Symbol.Edit, "Edit label") { ui.editLabel(name) } }
}

// Completed tasks. Those are not part of the state, so they are loaded when shown.

class Completed(val tasks: List<Task>?, val missing: Boolean, val hasMore: Boolean, val more: () -> Unit)

private val taskList = ListSerializer(Task.serializer())

@Composable
fun completedTasks(projectId: String? = null, search: String = ""): Completed {
    val ui = ui
    val state = state
    var limit by rememberSaveable { mutableIntStateOf(200) }
    val query = search.trim()
    val path = "/tasks/completed?limit=$limit" + (projectId?.let { "&project_id=$it" } ?: "") + if (query.isEmpty()) "" else "&search=${URLEncoder.encode(query, "UTF-8")}"
    val (result, missing) = loaded(path, taskList, if (query.isEmpty()) 0 else 250)
    // Shown while others are loading.
    var last by remember { mutableStateOf<List<Task>?>(null) }
    LaunchedEffect(result) { if (result != null) last = result }
    val gone by ui.space.gone.collectAsState()
    val all = result ?: last
    val tasks = remember(all, state, query, gone) {
        // The same as the server does.
        val words = fold(query).split(Regex("\\s+")).filter { it.isNotEmpty() }
        all?.let { loaded ->
            // What was completed on this device may not have reached the server yet.
            (state.data.tasks + loaded.filter { state.task(it.id) == null }).filter { it.isDone && (projectId == null || it.projectId == projectId) && it.id !in gone && (words.isEmpty() || fold("${it.content}\n${it.description}").let { text -> words.all { word -> word in text } }) }.sortedByDescending { it.completedAt }
        }
    }
    return Completed(tasks, missing && all == null, result != null && result.size >= limit) { limit += 200 }
}

@Composable
fun CompletedRow(task: Task, others: List<Task>, showProject: Boolean = false, modifier: Modifier = Modifier) {
    val ui = ui
    val tones = tones
    Row(modifier.fillMaxWidth().clickable { ui.openTask(task.id) }.padding(start = 8.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Check(task, true, size = 20.dp) { ui.actions.reopen(task, others) }
        Text(task.name, Modifier.weight(1f).padding(vertical = 9.dp), tones.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (showProject) Small(state.project(task.projectId)?.name.orEmpty(), Modifier.padding(start = 8.dp).widthIn(max = 110.dp), maxLines = 1)
        IconButton(Symbol.Trash, "Delete ${task.name}", size = 17.dp) { ui.actions.delete(listOf(task)) }
    }
}

/** All that was completed, by day. */
@Composable
fun rememberCompleted(projectId: String? = null, find: String = ""): LazyListScope.() -> Unit {
    val ui = ui
    val today = state.today
    var search by rememberSaveable { mutableStateOf(find) }
    val completed = completedTasks(projectId, search)
    val tasks = completed.tasks
    val days = remember(tasks) { tasks.orEmpty().groupBy { localDate(it.completedAt!!) } }
    return {
        item("search") {
            Row(Modifier.padding(start = 20.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(search, { search = it }, Modifier.weight(1f), hint = "Find a completed task", icon = Symbol.Search, sentences = false)
                if (!tasks.isNullOrEmpty()) IconButton(Symbol.Trash, if (search.isBlank() && !completed.hasMore) "Delete all" else "Delete these") {
                    val one = tasks.size == 1
                    ui.ask(
                        "Delete ${if (one) "this completed task" else "${tasks.size} completed tasks"}?", "You can restore ${if (one) "it" else "them"} from the trash for a while. Your statistics stay the same.", if (one) "Delete task" else "Delete tasks",
                    ) { ui.actions.delete(tasks) }
                }
            }
        }
        for ((day, list) in days) {
            item("done:$day") { GroupHeader(formatPastDay(day, today), list.size) }
            items(list.size, { "done:${list[it].id}" }) { CompletedRow(list[it], tasks.orEmpty(), projectId == null, Modifier.animateItem()) }
        }
        if (days.isEmpty()) item("none") {
            if (completed.missing) Empty("Not available right now", "Completed tasks can be seen offline once you have opened this page before.", icon = Symbol.Offline)
            else if (tasks == null) Loading()
            else if (search.isNotBlank()) Empty("Nothing found", mood = Mood.Puzzled)
            else Empty("Nothing completed yet", "Tasks you complete show up here, and can be brought back.", icon = Symbol.Done)
        }
        if (completed.hasMore) item("older") { Button("Show more", Modifier.padding(20.dp), onClick = completed.more) }
    }
}

@Composable
fun CompletedPage(find: String = "") {
    val content = rememberCompleted(find = find)
    PageFrame("Completed") { content() }
}
