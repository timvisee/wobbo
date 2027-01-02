// Finding things: projects and labels, search, and what happened.

package com.timvisee.wobbo.ui

import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.data.State
import java.net.URLEncoder
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import sh.calvin.reorderable.ReorderableItem
import sh.calvin.reorderable.rememberReorderableLazyListState

@Composable
fun BrowsePage() {
    val ui = ui
    val state = state
    val haptics = LocalHapticFeedback.current
    val me = state.user ?: return
    val open = state.available
    val mine = open.count { it.assigneeId == state.me }
    val waiting = state.waitingTasks.size
    val own = state.activeProjects.filter { !it.isInbox }
    val favorites = own.filter { it.favorite }
    val projects = own.filter { !it.favorite }
    val archived = state.data.projects.filter { it.archived }
    val favoriteLabels = state.labels.filter { state.label(it)?.favorite == true }
    val labels = state.labels - favoriteLabels.toSet()
    /** The others only make the list longer. */
    val unusedLabels = remember(state) { labels - state.open.flatMap { it.labels }.toSet() }
    var showUnused by rememberSaveable { mutableStateOf(false) }
    var showArchived by rememberSaveable { mutableStateOf(false) }

    @Composable
    fun ProjectItem(project: Project, modifier: Modifier = Modifier, onLongClick: Boolean = true) = Row(
        modifier.fillMaxWidth().background(tones.background).then(if (onLongClick) Modifier.pressable({ ui.projectMenu(project.id) }) { ui.openProject(project.id) } else Modifier.clickable { ui.openProject(project.id) }).padding(horizontal = 20.dp).heightIn(min = 48.dp),
        Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
    ) {
        ProjectMark(project)
        Text(project.name, Modifier.weight(1f), style = type.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (state.isShared(project.id)) Icon(Symbol.Users, tones.muted, 15.dp, modifier = Modifier.semantics { contentDescription = "Shared" })
        val count = state.countOf(project.id)
        if (count > 0) Small("$count")
    }
    @Composable
    fun LabelItem(name: String) = Item(name, Symbol.Label, color = labelColor(name), onLongClick = { ui.labelMenu(name) }) { ui.open(labelPath(name)) }

    var order by remember { mutableStateOf<List<Project>?>(null) }
    val list = rememberLazyListState()
    val reorder = rememberReorderableLazyListState(list) { from, to ->
        val current = order ?: projects
        val a = current.indexOfFirst { "project:${it.id}" == from.key }
        val b = current.indexOfFirst { "project:${it.id}" == to.key }
        if (a >= 0 && b >= 0) {
            order = current.toMutableList().apply { add(b, removeAt(a)) }
            haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
        }
    }
    LazyColumn(Modifier.fillMaxSize().background(tones.background).statusBarsPadding(), list, contentPadding = PaddingValues(sides(), 0.dp, sides(), 110.dp)) {
        item("account") {
            Row(Modifier.padding(start = 12.dp, end = 6.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).clip(shapes.medium).clickable(onClickLabel = "Accounts") { ui.accountSheet() }.padding(8.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                    Avatar(me.id, me.name, 36.dp)
                    Column(Modifier.weight(1f, false)) {
                        Text(me.name, style = type.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Small(ui.space.account.server.substringAfter("://"), maxLines = 1)
                    }
                    Icon(Symbol.Down, tones.muted, 14.dp)
                }
                val unread = state.data.unread.size
                Box {
                    IconButton(Symbol.Bell, if (unread > 0) "Notifications, $unread unread" else "Notifications") { ui.open("/notices") }
                    if (unread > 0) Box(Modifier.align(Alignment.TopEnd).padding(5.dp).heightIn(min = 17.dp).widthIn(min = 17.dp).background(tones.danger, CircleShape).padding(horizontal = 4.dp), Alignment.Center) {
                        Text(if (unread > 99) "99+" else "$unread", color = tones.background, style = type.labelSmall, fontWeight = FontWeight.Bold)
                    }
                }
                IconButton(Symbol.Settings, "Settings") { ui.open("/settings") }
            }
        }
        me.demoUntil?.let { item("demo") { DemoPill(it) } }
        item("pages") {
            Column {
                fun count(n: Int) = if (n > 0) "$n" else null
                Item("Inbox", Symbol.Inbox, end = count(state.data.projects.find { it.isInbox }?.let { state.countOf(it.id) } ?: 0), onLongClick = { ui.pageMenu("/inbox", "Inbox") }) { ui.open("/inbox") }
                if (mine > 0 || state.data.projects.any { state.isShared(it.id) }) Item("Assigned to me", Symbol.User, end = count(mine)) { ui.open("/assigned") }
                if (waiting > 0) Item("Waiting", Symbol.Wait, end = count(waiting)) { ui.open("/waiting") }
                Item("Completed", Symbol.Done) { ui.open("/completed") }
                if (state.uses(Feature.Statistics)) Item("Statistics", Symbol.Chart) { ui.open("/statistics") }
                Item("Activity", Symbol.Clock) { ui.open("/activity") }
                Item("Trash", Symbol.Trash, onLongClick = { ui.pageMenu("/trash", "Trash") }) { ui.open("/trash") }
            }
        }
        if (favorites.isNotEmpty() || favoriteLabels.isNotEmpty()) item("favorites") {
            Column {
                GroupHeader("Favorites")
                favorites.forEach { ProjectItem(it) }
                favoriteLabels.forEach { LabelItem(it) }
            }
        }
        item("projects") {
            GroupHeader("Projects") {
                if (state.uses(Feature.Templates)) IconButton(Symbol.Template, "Add from a template", size = 19.dp) { ui.useTemplate() }
                IconButton(Symbol.Plus, "New project", size = 20.dp) { ui.editProject() }
            }
        }
        val shown = order ?: projects
        items(shown.size, { "project:${shown[it].id}" }) { index ->
            val project = shown[index]
            ReorderableItem(reorder, "project:${project.id}") {
                fun move(to: Int) = CustomAccessibilityAction(if (to < index) "Move up" else "Move down") {
                    ui.actions.reorderProjects(shown.map { it.id }.toMutableList().apply { add(to, removeAt(index)) })
                    true
                }
                ProjectItem(project, Modifier.semantics { customActions = listOfNotNull(if (index > 0) move(index - 1) else null, if (index < shown.lastIndex) move(index + 1) else null) }.longPressDraggableHandle(
                    onDragStarted = { haptics.performHapticFeedback(HapticFeedbackType.LongPress); ui.space.setDragging(true); order = projects },
                    onDragStopped = {
                        val next = order
                        order = null
                        ui.space.setDragging(false)
                        if (next != null && next != projects) ui.actions.reorderProjects(next.map { it.id }) else ui.projectMenu(project.id)
                    },
                ), false)
            }
        }
        if (own.isEmpty()) item("first") { AddRow("Create your first project") { ui.editProject() } }
        if (archived.isNotEmpty()) item("archived") {
            Column {
                TextLink("${if (showArchived) "Hide" else "Show"} archived (${archived.size})", Modifier.padding(horizontal = 14.dp), tones.muted) { showArchived = !showArchived }
                if (showArchived) archived.forEach { ProjectItem(it) }
            }
        }
        item("labels") {
            Column {
                GroupHeader("Labels") { IconButton(Symbol.Plus, "New label", size = 20.dp) { ui.editLabel() } }
                (labels - unusedLabels.toSet()).forEach { LabelItem(it) }
                if (unusedLabels.isNotEmpty()) {
                    TextLink("${if (showUnused) "Hide" else "Show"} unused (${unusedLabels.size})", Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) { showUnused = !showUnused }
                    if (showUnused) unusedLabels.forEach { LabelItem(it) }
                }
                if (state.labels.isEmpty()) Small("Add a label to a task by typing @name.", Modifier.padding(horizontal = 20.dp))
            }
        }
    }
}

// Search.

private class Found(val key: String, val name: String, val icon: Symbol, val hint: String = "", val words: String = "", val color: androidx.compose.ui.graphics.Color? = null, val task: Task? = null, val run: () -> Unit)

@Composable
fun SearchPage() {
    val ui = ui
    val state = state
    var query by rememberSaveable { mutableStateOf("") }
    // Prepared once, as it takes long for thousands of tasks.
    val texts = remember(state) { state.open.map { it to fold("${it.name} ${it.description} ${it.labels.joinToString(" ") { label -> "@$label" }}") } }
    val places = remember(state) { ui.places(state) }
    val list = rememberLazyListState()
    var shown by remember(query) { mutableIntStateOf(60) }
    val results = remember(query, state, shown) {
        val words = fold(query).split(Regex("[\\s/]+")).filter { it.isNotEmpty() }
        fun matches(text: String) = fold(text).let { folded -> words.all { it in folded } }
        fun starts(text: String) = startsWords(fold(text), words)
        if (words.isEmpty()) return@remember emptyList()
        var more = 0
        val tasks = texts.filter { (_, text) -> words.all { it in text } }.map { (task) ->
            // Once for each, as sorting looks at them many times.
            val name = fold(task.name)
            task to if (startsWords(name, words)) 0 else if (words.all { it in name }) 1 else 2
        }.sortedWith(compareBy<Pair<Task, Int>> { it.second }.thenBy(byDate) { it.first }).map { it.first }.let { more = (it.size - shown).coerceAtLeast(0); it.take(shown) }.map { task ->
            Found(task.id, task.name, Symbol.Done, "${if (state.isWaiting(task)) "Waiting · " else ""}${state.project(task.projectId)?.name.orEmpty()}", task = task) { ui.openTask(task.id) }
        }
        val text = query.trim()
        val near = places.filter { starts(it.name) }.take(8)
        near + tasks + listOfNotNull(Found("more", "$more more", Symbol.Down) { shown += 200 }.takeIf { more > 0 }) + places.filter { it !in near && (matches(it.name) || starts("${it.hint} ${it.name} ${it.words}")) }.take(10) +
            Found("add", "Add task “$text”", Symbol.Plus) { ui.addTask(Defaults(text = text)) } +
            Found("completed", "Find “$text” in completed tasks", Symbol.Search) { ui.open("/completed/${android.net.Uri.encode(text)}") }
    }
    Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
        Field(query, {
            query = it
            // It would stay at what was on top, while better ones come above that.
            list.requestScrollToItem(0)
        }, Modifier.padding(horizontal = sides()).padding(horizontal = 16.dp, vertical = 10.dp), hint = "Find tasks, projects, settings and more", icon = Symbol.Search, focus = query.isEmpty(), action = androidx.compose.ui.text.input.ImeAction.Go, sentences = false) { results.firstOrNull()?.run?.invoke() }
        LazyColumn(Modifier.weight(1f).imePadding(), list, contentPadding = PaddingValues(sides(), 0.dp, sides(), 110.dp)) {
            if (query.isBlank()) {
                item("start") {
                    Column {
                        GroupHeader("Go to")
                        for (place in places.filter { it.hint.isEmpty() }.take(24)) Item(place.name, place.icon, color = place.color, lead = place.color?.let { { Box(Modifier.width(21.dp), Alignment.Center) { if (place.icon == Symbol.Label) Icon(Symbol.Label, it, 19.dp) else Dot(it) } } }, onClick = place.run)
                    }
                }
            } else items(results.size, { results[it].key }) { index ->
                val result = results[index]
                if (result.task != null) TaskRow(result.task, showProject = true)
                else Item(result.name, result.icon, end = result.hint.ifEmpty { null }, color = result.color, lead = result.color?.takeIf { result.icon == Symbol.List }?.let { { Box(Modifier.width(21.dp), Alignment.Center) { Dot(it) } } }, onClick = result.run)
            }
        }
    }
}

private fun Ui.places(state: State): List<Found> = buildList {
    fun page(name: String, path: String, icon: Symbol, words: String = "") = add(Found(path, name, icon, words = words) { open(path) })
    page("Inbox", "/inbox", Symbol.Inbox)
    page("Today", "/today", Symbol.Today)
    page("Upcoming", "/upcoming", Symbol.Upcoming)
    if (state.uses(Feature.Plan)) page("Plan my day", "/plan", Symbol.Sun)
    page("Assigned to me", "/assigned", Symbol.User)
    if (state.uses(Feature.Waiting) || state.waitingTasks.isNotEmpty()) page("Waiting", "/waiting", Symbol.Wait)
    page("Completed", "/completed", Symbol.Done)
    if (state.uses(Feature.Statistics)) page("Statistics", "/statistics", Symbol.Chart)
    page("Activity", "/activity", Symbol.Clock)
    page("Trash", "/trash", Symbol.Trash)
    page("Notifications", "/notices", Symbol.Bell)
    page("Settings", "/settings", Symbol.Settings)
    for (project in state.activeProjects) if (!project.isInbox) add(Found(project.id, project.name, Symbol.List, color = colorNamed(project.color)) { openProject(project.id) })
    for (label in state.labels) add(Found("@$label", "@$label", Symbol.Label, color = colorNamed(state.label(label)?.color)) { open(labelPath(label)) })
    add(Found("new", "New project", Symbol.Plus, "Do", "create list add") { editProject() })
    if (state.uses(Feature.Templates)) for (template in state.data.templates + EXAMPLES) add(Found("template ${template.id} ${template.name}", template.name, Symbol.Template, if (template.id.isEmpty()) "Use example" else "Use template", "templates") { useTemplate(template) })
    for (section in SETTINGS) if (section.feature == null || state.uses(section.feature)) add(Found(section.path, section.title, section.icon, "Settings", section.words) { open(section.path) })
    for (project in state.data.projects) if (project.archived) add(Found(project.id, project.name, Symbol.List, "Archived", color = colorNamed(project.color)) { openProject(project.id) })
}

// Lists that come from the server a part at a time.

class Feed<T>(val items: List<T>?, val missing: Boolean, val more: (() -> Unit)?)

@Composable
fun <P : Any, T> feed(path: String, type: KSerializer<P>, parts: (P) -> kotlin.Pair<List<T>, String?>, id: (T) -> String): Feed<T> {
    val ui = ui
    val (first, missing) = loaded(path, type)
    var older by remember(path) { mutableStateOf<List<T>>(emptyList()) }
    var cursor by remember(path) { mutableStateOf<String?>(null) }
    var started by remember(path) { mutableStateOf(false) }
    var busy by remember(path) { mutableStateOf(false) }
    val connection by ui.space.connection.collectAsState()
    if (first == null) return Feed(null, missing, null)
    val (items, next) = parts(first)
    val ids = items.map(id).toSet()
    val from = if (started) cursor else next
    return Feed(items + older.filter { id(it) !in ids }, false, if (from == null || !connection.online || busy) null else { {
        busy = true
        ui.launch {
            try {
                val (added, after) = parts(ui.space.api.get("$path${if ('?' in path) '&' else '?'}cursor=${URLEncoder.encode(from, "UTF-8")}", type))
                older = (older + added).distinctBy(id)
                cursor = after
                started = true
            } catch (error: ApiError) {
                ui.space.tell(error.message, error = true)
            }
            busy = false
        }
    } })
}

@Composable
fun NoticesPage() {
    val ui = ui
    val state = state
    val feed = feed("/notices", NoticePage.serializer(), { it.items to it.nextCursor }) { it.id }
    /** Read here, which the server may not know yet. */
    var read by remember { mutableStateOf(emptySet<String>()) }
    val isRead = { notice: Notice -> notice.readAt != null || notice.id in read }
    val items = feed.items.orEmpty()
    val groups = remember(items, read) { groupNotices(items, isRead) }
    PageFrame("Notifications", actions = {
        if (state.data.unread.isNotEmpty() && items.isNotEmpty()) TextLink("Mark all as read") {
            read = read + items.map { it.id }
            ui.actions.readAllNotices(items[0])
        }
        IconButton(Symbol.Settings, "Choose what to get on your devices") { ui.open("/settings/reminders") }
    }) {
        for (group in groups) item(group.first.id) {
            val first = group.first
            Row(Modifier.animateItem().fillMaxWidth().clickable {
                ui.actions.readNotices(items.filter { it.id in group.ids && !isRead(it) })
                read = read + group.ids
                val problem = PROBLEMS[first.kind]
                if (problem != null) ui.web(problem) else if (group.ids.size > 1) ui.open("/assigned") else if (first.taskId != null) ui.openTask(first.taskId) else ui.openProject(first.projectId)
            }.semantics { if (group.unread) stateDescription = "Unread" }.background(if (group.unread) tones.accentSoft.copy(0.45f) else tones.background).padding(horizontal = 20.dp, vertical = 11.dp), Arrangement.spacedBy(12.dp)) {
                if (first.kind == "due" || first.kind == "turn") Box(Modifier.size(30.dp).background(tones.hover, CircleShape), Alignment.Center) { Icon(if (first.kind == "due") Symbol.Clock else Symbol.User, tones.accent, 17.dp) }
                else if (first.kind in PROBLEMS) Box(Modifier.size(30.dp).background(tones.danger.copy(0.14f), CircleShape), Alignment.Center) { Icon(Symbol.Alert, tones.danger, 17.dp) }
                else Avatar(first.actorId, first.actor ?: "?", 30.dp)
                Column(Modifier.weight(1f)) {
                    Text(if (group.ids.size > 1) "${group.ids.size} tasks" else titleOf(first), style = type.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Small(if (group.ids.size > 1) "${first.actor?.ifEmpty { null } ?: "Someone"} assigned these to you" else describeNotice(first, state.today), maxLines = if (first.kind in PROBLEMS) Int.MAX_VALUE else 3)
                    val where = if (first.taskId != null) state.project(first.projectId) else null
                    if (where != null && !where.isInbox && group.ids.size == 1) Small(where.name, maxLines = 1)
                }
                Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    val day = localDate(first.at)
                    Small(if (day == state.today) formatTime(localTime(first.at)) else formatDate(day, state.today))
                    if (group.unread) Dot(tones.accent, 8.dp)
                }
            }
        }
        if (groups.isEmpty()) item("none") {
            if (feed.missing) Empty("Not available right now", "They show up once you’re connected again.", icon = Symbol.Offline)
            else if (feed.items == null) Loading()
            else Empty("All quiet", "You’ll see it here when someone assigns you a task or comments, and when a task is due.", Mood.Calm)
        }
        if (feed.more != null) item("more") { Button("Show more", Modifier.padding(20.dp), onClick = feed.more) }
    }
}

@Composable
fun ActivityPage(startAt: String?) {
    val ui = ui
    val state = state
    var projectId by rememberSaveable { mutableStateOf(startAt) }
    var person by rememberSaveable { mutableStateOf<String?>(null) }
    val people = (if (projectId != null) state.membersOf(projectId!!) else state.data.members.values.flatten()).distinctBy { it.id }.sortedBy { it.name.lowercase() }
    val query = listOfNotNull(projectId?.let { "project_id=$it" }, person?.let { "user_id=$it" }).joinToString("&")
    val feed = feed("/activity?$query", ActivityPage.serializer(), { it.items to it.nextCursor }) { it.id }
    val connection by ui.space.connection.collectAsState()
    val days = remember(feed.items, state) { feed.items.orEmpty().groupBy { localDate(it.at) }.map { (day, entries) -> day to grouped(entries, state.today, state.me) { state.project(it)?.name } } }
    val open = remember { mutableStateMapOf<String, Unit>() }
    PageFrame("Activity") {
        item("filters") {
            Column(Modifier.padding(horizontal = 20.dp)) {
                Select("Project", listOf<Pair<String?, String>>(null to "All projects") + state.data.projects.map { it.id to it.name }, projectId) { next ->
                    projectId = next
                    // Or nothing is found, without showing why.
                    if (next != null && state.membersOf(next).none { it.id == person }) person = null
                }
                if (people.size > 1) Select("Person", listOf<Pair<String?, String>>(null to "Everyone") + people.map { it.id to if (it.id == state.me) "${it.name} (you)" else it.name }, person) { person = it }
                if (!connection.online && feed.items != null) Small("From when you were last connected.")
            }
        }
        for ((day, groups) in days) {
            item("day:$day") { GroupHeader(formatPastDay(day, state.today)) }
            items(groups.size, { groups[it].id }) { index ->
                val group = groups[index]
                val entry = group.entries[0]
                val several = group.entries.size > 1
                fun show(each: Entry) = if (each.task == "trash") ui.open("/trash") else if (each.task != "gone" && each.taskId != null) ui.openTask(each.taskId) else Unit
                Row(Modifier.fillMaxWidth().clickable { if (!several) show(entry) else if (group.id in open) open -= group.id else open[group.id] = Unit }.padding(horizontal = 20.dp, vertical = 9.dp), Arrangement.spacedBy(12.dp)) {
                    Avatar(entry.user?.id, entry.user?.name ?: "?", 28.dp)
                    Column(Modifier.weight(1f)) {
                        if (entry.taskId != null && !several) Text(plainOf(entry.content), style = type.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text("${who(entry, state.me)} ${group.text}", style = type.bodySmall)
                        if (!several && entry.task == "trash") Small("In the trash")
                        if (several && group.id in open) for (each in group.entries) TextLink(plainOf(each.content), color = if (each.task == "gone") tones.muted else tones.accent) { show(each) }
                        else if (several) Small(group.entries.joinToString { plainOf(it.content) }, maxLines = 1)
                    }
                    Column(Modifier.widthIn(max = 110.dp), horizontalAlignment = Alignment.End) {
                        Small(formatTime(localTime(entry.at)))
                        if (projectId == null) Small(state.project(entry.projectId)?.name.orEmpty(), maxLines = 1)
                    }
                }
            }
        }
        if (days.isEmpty()) item("none") {
            if (feed.missing) Empty("Not available right now", "Activity can be seen offline once you have opened this page before.", icon = Symbol.Offline)
            else if (feed.items == null) Loading() else Empty("No activity yet", "Shows who adds, changes and completes tasks.", icon = Symbol.Clock)
        }
        if (feed.more != null) item("more") { Button("Show more", Modifier.padding(20.dp), onClick = feed.more) }
    }
}

/** A deleted task, followed by its subtasks. */
@Serializable
private data class Trashed(val id: String, val deletedAt: Long = 0, val tasks: List<Task> = emptyList())
private val trashList = ListSerializer(Trashed.serializer())

@Composable
fun TrashPage() {
    val ui = ui
    val state = state
    val (loaded, missing) = loaded("/trash", trashList)
    var removed by remember { mutableStateOf(emptySet<String>()) }
    // What was restored on this device may not have reached the server yet.
    val trash = loaded?.filter { state.task(it.id) == null && it.id !in removed && it.tasks.isNotEmpty() }
    val days = plural(state.data.server.keepDeletedDays, "day")
    PageFrame("Trash", actions = {
        if (!trash.isNullOrEmpty()) TextLink("Empty trash", color = tones.danger) {
            ui.emptyTrash { removed = removed + trash.map { it.id } }
        }
    }) {
        if (!trash.isNullOrEmpty()) item("about") { Small("Deleted tasks are kept for $days, along with their subtasks and comments.", Modifier.padding(horizontal = 20.dp)) }
        for ((day, items) in trash.orEmpty().groupBy { localDate(it.deletedAt) }) {
            item("day:$day") { GroupHeader(formatPastDay(day, state.today)) }
            items(items.size, { items[it].id }) { index ->
                val item = items[index]
                val task = item.tasks[0]
                Row(Modifier.animateItem().fillMaxWidth().padding(start = 20.dp, end = 6.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        TaskName(task.content, maxLines = 2, struck = task.isDone)
                        Small(listOfNotNull(state.project(task.projectId)?.name, if (item.tasks.size > 1) plural(item.tasks.size - 1, "subtask") else null).joinToString(" · "))
                    }
                    TextLink("Restore", about = "Restore ${task.name}") {
                        ui.actions.restore(item.tasks)
                        ui.tell("Restored to ${state.project(task.projectId)?.name ?: "its project"}", "Open") { ui.openTask(task.id) }
                    }
                    IconButton(Symbol.Trash, "Delete ${task.name} for good", size = 18.dp) {
                        ui.ask("Delete ${quoted(task.name)} for good?", "This can’t be undone.", "Delete task") { ui.ask("DELETE", "/trash/${item.id}") { removed = removed + item.id } }
                    }
                }
            }
        }
        if (trash.isNullOrEmpty()) item("none") {
            if (missing) Empty("Not available right now", "The trash can be seen offline once you have opened this page before.", icon = Symbol.Offline)
            else if (trash == null) Loading() else Empty("The trash is empty", "Tasks you delete are kept here for $days, so you can bring them back.", icon = Symbol.Trash)
        }
    }
}

// Statistics.

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StatisticsPage() {
    val ui = ui
    val state = state
    val today = state.today
    val (stats, missing) = loaded("/stats", Stats.serializer())
    var period by remember { mutableStateOf(Period.entries.find { it.name == ui.prefs.getString("statistics", null) } ?: Period.Day) }
    PageFrame("Statistics") {
        if (stats == null) return@PageFrame item("none") { if (missing) Empty("Not available offline yet", "Statistics show up here after opening this page once with a connection.", icon = Symbol.Chart) else Loading() }
        item("all") {
            val goal = state.settings.goal
            val weekStart = state.settings.weekStart
            val completed = remember(stats) { stats.recent.map { localDate(it.at) to it.projectId } }
            val byDay = remember(completed) { completed.groupingBy { it.first }.eachCount() }
            val done = byDay[today] ?: 0
            val week = startOfWeek(today, weekStart)
            fun between(from: String, to: String) = completed.count { it.first in from..to }
            // Up to the same day, so that the comparison is fair.
            val more = between(week, today) - between(addDays(week, -7), addDays(today, -7))
            val inARow = streak(byDay.keys, today)
            val longest = longestStreak(byDay.keys)
            val overdue = state.open.count { isOverdue(it, today) }
            Column(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(10.dp)) {
                Row(Modifier.height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                    Tile(Symbol.Goal, "Completed today", "$done", if (goal > 0) "of $goal" else "", if (goal == 0) "" else if (done >= goal) "Goal reached" else "${goal - done} to go", if (goal > 0) (done.toFloat() / goal).coerceAtMost(1f) else null)
                    Tile(Symbol.Week, "This week", "${between(week, today)}", "", if (more == 0) "Same as last week by now" else "${kotlin.math.abs(more)} ${if (more > 0) "more" else "fewer"} than last week by now")
                }
                Row(Modifier.height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                    Tile(Symbol.Streak, "Streak", "$inARow", if (inARow == 1) "day" else "days", if (inARow > 0 && done == 0) "Complete a task to keep it going" else if (longest > inARow) "Longest was ${plural(longest, "day")}" else if (inARow > 1) "Your longest so far" else "Days in a row with a completed task")
                    Tile(Symbol.Trophy, "All time", "%,d".format(stats.total), "", "${state.open.size} open${if (overdue > 0) ", $overdue overdue" else ""}")
                }
                if (stats.total == 0) return@Column Empty("Nothing to count yet", "Complete a task and it shows up here.", icon = Symbol.Chart)
                val unit = period.name.lowercase()
                Choices(Period.entries.map { it to it.title }, period, Modifier.padding(top = 8.dp)) { period = it; ui.prefs.edit().putString("statistics", it.name).apply() }
                val starts = periods(today, period, weekStart)
                val perPeriod = remember(completed, period) { completed.groupingBy { startOf(it.first, period, weekStart) }.eachCount() }
                val inRange = completed.filter { it.first >= starts[0] }
                val active = inRange.minOfOrNull { it.first }?.let { daysBetween(it, today) + 1 } ?: 0
                Heading("Completed per $unit", Modifier.padding(top = 8.dp))
                Small("${inRange.size} in total${if (active > 1) ", %.1f a day on average".format(inRange.size.toFloat() / active) else ""}")
                Columns(starts.map { key ->
                    val name = when (period) { Period.Day -> format(key, "EEEdMMM"); Period.Week -> "Week of ${format(key, "dMMM")}"; Period.Month -> format(key, "MMMMy") }
                    Bar(format(key, if (period == Period.Month) "MMM" else "dMMM"), name, perPeriod[key] ?: 0)
                }, if (period == Period.Day && goal > 0) goal else null)
                Heading("Past year", Modifier.padding(top = 12.dp))
                busiestWeekday(byDay)?.let { Small("Most gets done on ${DAY_NAMES[it]}s") }
                Heatmap(byDay)
                val projects = inRange.groupingBy { state.project(it.second)?.id }.eachCount().entries.sortedByDescending { it.value }
                if (projects.isNotEmpty()) Heading("By project", Modifier.padding(top = 12.dp))
                val rows = (if (projects.size > 9) projects.take(8) else projects).map { (id, count) -> Triple(id?.let(state::project)?.name ?: "Deleted or left", colorNamed(id?.let(state::project)?.color), count) } +
                    if (projects.size > 9) listOf(Triple("${projects.size - 8} other projects", colorNamed("gray"), projects.drop(8).sumOf { it.value })) else emptyList()
                val most = rows.maxOfOrNull { it.third } ?: 1
                for ((name, color, count) in rows) Column(Modifier.semantics(true) { contentDescription = "$name: $count" }, Arrangement.spacedBy(4.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Dot(color, 9.dp)
                        Text(name, Modifier.weight(1f), style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Small("$count")
                    }
                    Box(Modifier.fillMaxWidth(count.toFloat() / most).height(8.dp).background(tones.accent, CircleShape))
                }
            }
        }
    }
}

@Composable
private fun RowScope.Tile(icon: Symbol, title: String, value: String, unit: String, note: String, part: Float? = null) = Column(Modifier.weight(1f).fillMaxHeight().clip(shapes.large).background(tones.row).padding(14.dp), Arrangement.spacedBy(3.dp)) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, tones.accent, 16.dp)
        Small(title, maxLines = 1)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.Bottom) {
        Text(value, style = type.headlineMedium)
        if (unit.isNotEmpty()) Small(unit, Modifier.padding(bottom = 4.dp))
    }
    if (part != null) Box(Modifier.fillMaxWidth().height(5.dp).clip(CircleShape).background(tones.line)) { Box(Modifier.fillMaxHeight().fillMaxWidth(part).background(tones.accent, CircleShape)) }
    if (note.isNotEmpty()) Small(note)
}

private class Bar(val label: String, val name: String, val value: Int)

/** A column chart. Tap one to see its value. */
@Composable
private fun Columns(columns: List<Bar>, target: Int?) {
    val tones = tones
    var active by remember(columns.size) { mutableStateOf<Int?>(null) }
    val most = maxOf(columns.maxOf { it.value }, target ?: 0, 1)
    val step = listOf(1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000).find { most.toFloat() / it <= 4 } ?: ((most + 3) / 4)
    val top = (most + step - 1) / step * step
    Column(Modifier.semantics(true) { contentDescription = columns.joinToString { "${it.name}: ${it.value}" } }) {
        Small(active?.let { "${columns[it].name}: ${columns[it].value}" } ?: if (target != null) "The dashed line is your goal of $target" else "Tap a column to see its value")
        Row(Modifier.padding(top = 8.dp)) {
            Column(Modifier.height(170.dp).padding(end = 7.dp), Arrangement.SpaceBetween, Alignment.End) { for (tick in top downTo 0 step step) Text("$tick", color = tones.muted, style = type.labelSmall) }
            Canvas(Modifier.weight(1f).padding(vertical = 7.dp).height(156.dp).pointerInput(columns.size) { detectTapGestures { at -> active = (at.x / size.width * columns.size).toInt().coerceIn(0, columns.lastIndex) } }) {
                for (tick in 0..top step step) (size.height * (1 - tick.toFloat() / top)).let { drawLine(tones.line, Offset(0f, it), Offset(size.width, it), 1.dp.toPx()) }
                val slot = size.width / columns.size
                columns.forEachIndexed { i, column ->
                    val height = size.height * column.value / top
                    if (column.value > 0) drawRoundRect(tones.accent.copy(if (active == null || active == i) 1f else 0.45f), Offset(i * slot + slot * 0.14f, size.height - height), Size(slot * 0.72f, height), CornerRadius(3.dp.toPx()))
                }
                if (target != null) (size.height * (1 - target.toFloat() / top)).let { drawLine(tones.soon, Offset(0f, it), Offset(size.width, it), 1.5.dp.toPx(), pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(12f, 9f))) }
            }
        }
        Row(Modifier.fillMaxWidth().padding(start = 22.dp), Arrangement.SpaceBetween) { for (i in listOf(0, columns.size / 2, columns.lastIndex)) Text(columns[i].label, color = tones.muted, style = type.labelSmall) }
    }
}

/** A year of days, darker when more happened. */
@Composable
private fun Heatmap(counts: Map<String, Int>) {
    val state = state
    val tones = tones
    val today = state.today
    val weekStart = state.settings.weekStart
    val weeks = remember(today, weekStart) { weeksUntil(today, weekStart) }
    val steps = remember(counts) { thresholds(weeks.flatMap { it.days }.map { counts[it] ?: 0 }) }
    var active by remember { mutableStateOf<String?>(null) }
    val scroll = rememberScrollState()
    // What happened lately matters most.
    LaunchedEffect(scroll.maxValue) { scroll.scrollTo(scroll.maxValue) }
    Column(Modifier.semantics(true) { contentDescription = "${weeks.flatMap { it.days }.sumOf { counts[it] ?: 0 }} completed in the past year" }, Arrangement.spacedBy(6.dp)) {
        Column(Modifier.horizontalScroll(scroll)) {
            Row { for (week in weeks) Box(Modifier.width(15.dp)) { if (week.month.isNotEmpty()) Text(week.month, Modifier.wrapContentWidth(Alignment.Start, true), tones.muted, style = type.labelSmall, softWrap = false, maxLines = 1) } }
            Canvas(Modifier.size((15 * weeks.size).dp, (15 * 7).dp).pointerInput(weeks) { detectTapGestures { at -> active = weeks.getOrNull((at.x / 15.dp.toPx()).toInt())?.days?.getOrNull((at.y / 15.dp.toPx()).toInt()) } }) {
                val cell = 15.dp.toPx()
                weeks.forEachIndexed { x, week ->
                    week.days.forEachIndexed { y, day ->
                        val level = levelOf(counts[day] ?: 0, steps)
                        drawRoundRect(if (level == 0) tones.hover else tones.accent.copy(0.25f * level), Offset(x * cell, y * cell), Size(cell - 2.dp.toPx(), cell - 2.dp.toPx()), CornerRadius(3.dp.toPx()))
                        if (day == active) drawRoundRect(tones.text, Offset(x * cell, y * cell), Size(cell - 2.dp.toPx(), cell - 2.dp.toPx()), CornerRadius(3.dp.toPx()), androidx.compose.ui.graphics.drawscope.Stroke(1.5.dp.toPx()))
                    }
                }
            }
        }
        Small(active?.let { "${format(it, "EEEdMMMy")}: ${counts[it] ?: 0} completed" } ?: "Tap a day to see how much was completed")
    }
}
