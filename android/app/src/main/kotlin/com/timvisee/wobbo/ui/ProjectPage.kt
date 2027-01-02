// A project, as a list or a board.

package com.timvisee.wobbo.ui

import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.stateDescription
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.draw.shadow
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.zIndex
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.State
import com.timvisee.wobbo.data.allSectionsOf
import com.timvisee.wobbo.data.sectionsOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlin.math.floor
import kotlin.math.ceil
import kotlin.math.abs
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.gestures.snapping.SnapLayoutInfoProvider

@Composable
fun picture(projectId: String, image: String?): ImageBitmap? {
    val ui = ui
    val value by produceState<ImageBitmap?>(null, projectId, image) {
        value = if (image == null) null else ui.space.picture(projectId, image)?.let { bytes -> withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap() } }
    }
    return value
}

/** The top of a project, when that has a header. */
@Composable
fun LookHeader(look: Look, color: String, picture: ImageBitmap?, modifier: Modifier = Modifier) {
    val shade = colorNamed(look.tint ?: color)
    if (look.header == "image") {
        if (picture != null) Image(picture, null, modifier, BiasAlignment(0f, (look.position ?: 50) / 50f - 1), ContentScale.Crop) else Box(modifier.background(shade.copy(0.3f)))
    } else if (look.header != null) HeaderArt(look.header, shade, modifier = modifier)
}
val Look.hasHeader get() = header in HEADERS || (header == "image" && image != null)

@Composable
fun ProjectPage(id: String) {
    val project = if (id == "inbox") state.data.projects.find { it.isInbox } else state.project(id)
    val ui = ui
    if (project == null) {
        val connection by ui.space.connection.collectAsState()
        Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
            TopBar()
            if (connection.loaded || !connection.online) Empty("This project isn’t here", "It was deleted, or you no longer have access to it.", Mood.Puzzled) else Loading()
        }
        return
    }
    // The menu around it stays as it is.
    Tinted(project.id) { ProjectContent(project, project.look?.takeIf { state.settings.looks }) }
}

/** With the tint of a project, for a page or sheet about it. */
@Composable
fun Tinted(projectId: String?, content: @Composable () -> Unit) {
    val state = state
    val page = tones
    val tint = if (state.settings.looks) state.project(projectId)?.look?.tint else null
    Surface(remember(page, tint) { if (tint == null) page else Tones(page.palette.tinted(tint)) }, content)
}

/** What a project shows, by section or otherwise. */
private class BoardColumn(val key: String, val title: String?, val section: Section?, val tasks: List<Task>, val input: JsonObject?, val completed: List<Task>, val drop: Drop?)

@Composable
private fun ProjectContent(project: Project, look: Look?) {
    val ui = ui
    val state = state
    val tones = tones
    val view = state.viewOf(Page.Project, project)
    val all = remember(state, project.id) { state.data.tasks.filter { it.projectId == project.id && it.parentId == null && !it.isDone && !state.isPutAway(it) } }
    val tasks = remember(all, view, state) { (if (view.waiting) all else all.filter { !state.isWaiting(it) }).sortedWith(comparatorOf(view.sort)) }
    val sections = state.data.sectionsOf(project.id)
    val archived = state.data.allSectionsOf(project.id).filter { it.archived }
    val members = state.membersOf(project.id)
    // Show completed tasks where they were, instead of below everything. Other groups say little about those.
    val inside = view.completed && view.group == GroupBy.Section && state.settings.completedIn == "section"
    val completed = if (inside) completedTasks(project.id) else null
    val completedBySection = remember(completed?.tasks) {
        val ids = completed?.tasks.orEmpty().map { it.id }.toSet()
        // Subtasks are part of the task that was completed with them.
        completed?.tasks.orEmpty().filter { it.parentId == null || it.parentId !in ids }.groupBy { it.sectionId }
    }
    val columns = remember(tasks, sections, view, completedBySection, project, state) {
        if (view.group == GroupBy.Section) {
            val drop = { section: String? ->
                { ids: List<String>, moved: Task, others: List<Task> ->
                    val manual = view.sort == Sort.Manual
                    // Subtasks stay with the task that they are part of.
                    val tops = others.filter { it.parentId == null && it.sectionId != section }
                    val away = if (manual || (moved.sectionId == section && moved.parentId == null)) tops else tops + moved
                    if (away.isNotEmpty()) ui.actions.update(away, null) { jsonOf("section_id" to section) }
                    if (manual) ui.actions.reorder(ids, moved, project.id, section)
                    // It goes back, which looks like a mistake without saying why.
                    else if (away.isEmpty() && others.isEmpty() && ids != tasks.filter { it.sectionId == section }.map { it.id })
                        ui.tell("Tasks here have a fixed order: ${view.sort.title.lowercase()}", "Sort by hand") { ui.actions.changeView(Page.Project, view.copy(sort = Sort.Manual), project) }
                }
            }
            val bare = tasks.filter { it.sectionId == null }
            listOfNotNull(
                BoardColumn("none", if (project.isBoard) "No section" else null, null, bare, jsonOf("section_id" to null), completedBySection[null].orEmpty(), drop(null)).takeIf { !project.isBoard || bare.isNotEmpty() || null in completedBySection || sections.isEmpty() },
            ) + sections.map { section -> BoardColumn(section.id, section.name, section, tasks.filter { it.sectionId == section.id }, jsonOf("section_id" to section.id), completedBySection[section.id].orEmpty(), drop(section.id)) }
        } else state.groupsOf(tasks, view, project, project.isBoard).map { group ->
            val input = group.input ?: JsonObject(emptyMap()).takeIf { view.group == GroupBy.None }
            BoardColumn(group.key, group.title.ifEmpty { null }, null, group.tasks, input, emptyList(), when {
                view.group == GroupBy.None -> if (view.sort == Sort.Manual) { ids, _, _ -> ui.actions.reorder(ids) } else null
                view.group == GroupBy.Label -> null
                // Groups can be moved between, other than those like “later”.
                else -> { ids, moved, others ->
                    val away = (others + moved).filter { each -> group.tasks.none { it.id == each.id } }
                    if (group.input != null && away.isNotEmpty()) ui.actions.update(away, null) { group.input }
                    else if (group.input != null && others.isEmpty() && ids != group.tasks.map { it.id })
                        ui.tell("Tasks in these groups have a fixed order", "Show sections") { ui.actions.changeView(Page.Project, view.copy(sort = Sort.Manual, group = GroupBy.Section), project) }
                }
            })
        }
    }
    val bare = all.isEmpty() && sections.isEmpty() && archived.isEmpty() && !view.completed
    val header: @Composable () -> Unit = {
        if (look?.hasHeader == true) LookHeader(look, project.color, picture(project.id, look.image.takeIf { look.header == "image" }), Modifier.across(sides()).height(118.dp))
        TemplateBanner(project)
        DoubleBanner(project)
        Row(Modifier.padding(start = 20.dp, end = 12.dp, top = 6.dp, bottom = 8.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
            if (look?.emoji != null) Text(look.emoji, fontSize = 27.sp)
            Column(Modifier.weight(1f)) {
                Text(project.name, style = type.headlineMedium)
                if (project.archived) Small("Archived")
            }
            if (members.size > 1) Row(Modifier.clip(shapes.medium).clickable(role = Role.Button) { ui.shareProject(project.id) }.semantics(true) { contentDescription = "People in this project" }.padding(6.dp), Arrangement.spacedBy((-7).dp), Alignment.CenterVertically) {
                for (member in members.take(4)) Avatar(member.id, member.name, 27.dp, Modifier.border(1.5.dp, tones.background, CircleShape))
                if (members.size > 4) Small("+${members.size - 4}", Modifier.padding(start = 12.dp))
            }
        }
    }
    val actions: @Composable RowScope.() -> Unit = {
        ViewButton(Page.Project, project)
        IconButton(Symbol.More, "Project actions") { ui.projectMenu(project.id) }
    }
    val nothing: @Composable () -> Unit = {
        if (project.isInbox) Empty("Your inbox is empty", "New tasks land here unless you pick a project. Sort them out whenever it suits you.", Mood.Calm)
        else Empty("A fresh start", "Add the first task, or paste a list to add several at once. Sections help to split up bigger projects.", Mood.Hello)
    }
    if (project.isBoard) return Board(project, columns, view, actions, header, bare, nothing, completed, all.size - tasks.size, archived.size)

    var folded by remember { mutableStateOf(ui.prefs.getStringSet("folded ${project.id}", emptySet()).orEmpty().toSet()) }
    /** Those that were unfolded, for when they start out folded. */
    var opened by remember { mutableStateOf(ui.prefs.getStringSet("opened ${project.id}", emptySet()).orEmpty().toSet()) }
    fun isFolded(key: String) = key in folded || (state.settings.foldSections && key !in opened)
    fun fold(key: String) {
        if (isFolded(key)) { folded -= key; opened += key } else { folded += key; opened -= key }
        ui.prefs.edit().putStringSet("folded ${project.id}", folded).putStringSet("opened ${project.id}", opened).apply()
    }
    val list = rememberLazyListState()
    val groups = columns.map { column ->
        val isFolded = column.section != null && isFolded(column.key)
        Group(
            "column:${column.key}", if (isFolded) emptyList() else column.tasks, hideDate = column.key == "today",
            header = column.title?.let { title -> {
                Row(Modifier.fillMaxWidth().padding(start = if (column.section != null) 10.dp else 20.dp, end = 6.dp, top = 14.dp).then(if (column.section != null) Modifier.clickable(onClickLabel = if (isFolded) "Unfold" else "Fold") { fold(column.key) }.semantics { stateDescription = if (isFolded) "Folded" else "Unfolded"; heading() } else Modifier).heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (column.section != null) Icon(Symbol.Down, tones.muted, 16.dp, modifier = Modifier.padding(end = 5.dp).rotate(if (isFolded) -90f else 0f))
                    Heading(title, Modifier.weight(1f), if (column.tasks.isEmpty()) "" else "${column.tasks.size}", inside = column.section != null)
                    if (column.section != null) {
                        IconButton(Symbol.Plus, "Add task to $title", size = 19.dp) { ui.addTask(Defaults(project.id, column.section.id)) }
                        IconButton(Symbol.More, "Section actions", size = 19.dp) { ui.sectionMenu(project, column.section) }
                    }
                }
            } },
            footer = if (column.completed.isEmpty() || isFolded) null else { { CompletedInside(column.completed, completed?.tasks.orEmpty()) } },
            drop = column.drop, ordered = view.sort == Sort.Manual && view.group in listOf(GroupBy.Section, GroupBy.None),
        )
    }
    val shown = rememberGroups(list, groups, view.waiting)
    val below = if (view.completed && !inside) rememberCompleted(project.id) else null
    PageFrame("", list = list, actions = actions, name = project.name, header = header) {
        groups(shown)
        waitingHint(all.size - tasks.size, Page.Project, project)
        if (archived.isNotEmpty()) item("archived") { ArchivedLink(project, archived.size) }
        if (bare) item("bare") { nothing() }
        if (completed?.missing == true) item("missing") { Small("Completed tasks are not available right now.", Modifier.padding(20.dp)) }
        if (completed?.hasMore == true) item("older") { Button("Show older completed tasks", Modifier.padding(20.dp), onClick = completed.more) }
        if (below != null) {
            item("completed") { GroupHeader("Completed") }
            below()
        }
    }
}

@Composable
private fun ArchivedLink(project: Project, count: Int) {
    val ui = ui
    TextLink("Archived sections ($count)", Modifier.padding(horizontal = 20.dp, vertical = 6.dp), tones.muted) { ui.archivedSections(project) }
}

/** What is in them, and ways to get them back. */
private fun Ui.archivedSections(project: Project) = sheet("Archived sections", project = { project.id }) { close ->
    val state = state
    val archived = state.data.allSectionsOf(project.id).filter { it.archived }
    LaunchedEffect(archived.isEmpty()) { if (archived.isEmpty()) close() }
    Column(Modifier.padding(bottom = 16.dp)) {
        for (section in archived) key(section.id) {
            val tasks = state.data.tasks.filter { it.sectionId == section.id && it.parentId == null && !it.isDone }.sortedWith(byPosition)
            Row(Modifier.padding(start = 20.dp, end = 8.dp).heightIn(min = 46.dp), verticalAlignment = Alignment.CenterVertically) {
                Heading(section.name, Modifier.weight(1f), if (tasks.isEmpty()) "" else "${tasks.size}")
                Button("Unarchive") { actions.archiveSection(section, false) }
                IconButton(Symbol.Trash, "Delete ${section.name}", size = 19.dp) { close(); askDeleteSection(section) }
            }
            for (task in tasks.take(20)) key(task.id) {
                Text(task.name, Modifier.fillMaxWidth().clickable { close(); openTask(task.id) }.padding(horizontal = 20.dp, vertical = 9.dp), color = tones.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (tasks.size > 20) Small("And ${tasks.size - 20} more", Modifier.padding(horizontal = 20.dp, vertical = 4.dp))
        }
    }
}

@Composable
private fun CompletedInside(tasks: List<Task>, all: List<Task>) = Column {
    var most by remember { mutableIntStateOf(10) }
    for (task in tasks.take(most)) key(task.id) { CompletedRow(task, all) }
    if (tasks.size > most) TextLink("${tasks.size - most} more completed", Modifier.padding(start = 46.dp)) { most += 50 }
}

// The board. A task that is held can go to any column.

private class Held(val task: Task, val start: Rect, val from: Offset) {
    var at by mutableStateOf(from)
    /** The column it is above, and where in there. */
    var target by mutableStateOf<Pair<String, Int>?>(null)
    var moved = false
    val shift get() = at - from
}

/** A section on its way to another place. */
private class Carried(val key: String, order: List<String>, /** Where it was on the screen. */ val left: Float, private val from: Float) {
    var order by mutableStateOf(order)
    var at by mutableStateOf(from)
    var moved = false
    val shift get() = at - from
}

@Composable
private fun Board(
    project: Project, columns: List<BoardColumn>, view: View, actions: @Composable RowScope.() -> Unit, header: @Composable () -> Unit, bare: Boolean, nothing: @Composable () -> Unit, completed: Completed?, hidden: Int, archived: Int,
) {
    val ui = ui
    val tones = tones
    val haptics = LocalHapticFeedback.current
    val density = LocalDensity.current
    val across = rememberScrollState()
    val scrolls = remember { HashMap<String, ScrollState>() }
    val columnBounds = remember { HashMap<String, Rect>() }
    /** What scrolls in each, without the title and the button. */
    val listBounds = remember { HashMap<String, Rect>() }
    val cardBounds = remember { HashMap<String, Rect>() }
    var root by remember { mutableStateOf(Offset.Zero) }
    var held by remember { mutableStateOf<Held?>(null) }
    /** A section that is being moved, and the order that it leads to. */
    var carried by remember { mutableStateOf<Carried?>(null) }
    val latest by rememberUpdatedState(columns)
    val shownColumns = carried?.order?.let { order -> columns.sortedBy { column -> order.indexOf(column.key).let { if (column.section == null) -1 else if (it < 0) order.size else it } } } ?: columns
    // Nearly as wide as a phone, with a bit of the next one.
    val width = minOf(LocalConfiguration.current.screenWidthDp * 0.86f, 340f).dp
    val step = with(density) { (width + COLUMN_GAP).toPx() }
    val snap = remember(across, step) { ColumnSnap(across, step) }

    /** Where the one that is carried is now, next to the place that it has in the row. */
    val side = with(density) { 12.dp.toPx() }
    fun strayed(carried: Carried, index: Int) = carried.left + carried.shift - (side + index * step - across.value)
    /** Trades places once it's more than halfway over the next one. */
    fun carry(carried: Carried) {
        val first = latest.count { it.section == null }
        val from = carried.order.indexOf(carried.key)
        val to = ((carried.left + carried.shift + across.value - side) / step).roundToInt().minus(first).coerceIn(0, carried.order.lastIndex)
        if (to == from || from < 0) return
        haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
        carried.order = carried.order.toMutableList().apply { add(to, removeAt(from)) }
    }
    LaunchedEffect(carried) {
        val current = carried
        if (current == null) {
            if (!across.isScrollInProgress) across.animateScrollTo(snap.nearest().roundToInt())
            return@LaunchedEffect
        }
        val edge = with(density) { 64.dp.toPx() }
        while (true) {
            val x = current.at - root.x
            val by = if (x < edge) x - edge else if (x > across.viewportSize - edge) x - (across.viewportSize - edge) else 0f
            if (by != 0f && current.moved) across.dispatchRawDelta((by / edge).coerceIn(-1f, 1f) * 14)
            if (current.moved) carry(current)
            delay(16)
        }
    }

    fun aim(held: Held) {
        val center = held.start.translate(held.shift).center
        val key = columnBounds.entries.firstOrNull { (key, bounds) -> held.at.x in bounds.left..bounds.right && latest.any { it.key == key } }?.key ?: return
        val column = latest.first { it.key == key }
        if (column.drop == null) return
        // Any place in the column it's in, but others can have their own order.
        val index = column.tasks.filter { it.id != held.task.id }.count { task -> cardBounds[task.id]?.let { it.center.y < center.y } == true }
        val next = key to index
        if (next != held.target) {
            if (held.target != null) haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
            held.target = next
        }
    }
    fun drop(held: Held) {
        val (key, index) = held.target ?: return
        val column = latest.find { it.key == key } ?: return
        val ids = column.tasks.map { it.id }.filter { it != held.task.id }.toMutableList()
        ids.add(index.coerceIn(0, ids.size), held.task.id)
        if (ids != column.tasks.map { it.id } || ui.selection.size > 1) column.drop?.withSelected(ui, ids, held.task)
    }
    // Scroll along while something is held near a side.
    LaunchedEffect(held) {
        val current = held
        // It can end between two columns.
        if (current == null) {
            if (!across.isScrollInProgress) across.animateScrollTo(snap.nearest().roundToInt())
            return@LaunchedEffect
        }
        val edge = with(density) { 72.dp.toPx() }
        val screen = with(density) { across.viewportSize.toFloat() }
        while (true) {
            val x = current.at.x
            val by = if (x < edge) -(edge - x) else if (x > screen - edge) x - (screen - edge) else 0f
            // Not with something that another touch can interrupt, as that would end this.
            if (by != 0f && current.moved) across.dispatchRawDelta((by / edge).coerceIn(-1f, 1f) * 16)
            current.target?.first?.let { key ->
                val bounds = listBounds[key] ?: return@let
                // Less of it when there is little room, or the middle would scroll too.
                val edge = minOf(edge, bounds.height / 3)
                if (edge <= 0) return@let
                val y = current.at.y
                val down = if (y < bounds.top + edge) -(bounds.top + edge - y) else if (y > bounds.bottom - edge) y - (bounds.bottom - edge) else 0f
                if (down != 0f && current.moved) scrolls[key]?.dispatchRawDelta((down / edge).coerceIn(-1f, 1f) * 14)
            }
            if (current.moved) aim(current)
            delay(16)
        }
    }
    DisposableEffect(Unit) { onDispose { if (held != null || carried != null) ui.space.setDragging(false) } }

    // On its side, a phone has hardly any room for columns below all of that.
    val short = LocalConfiguration.current.screenHeightDp < 480
    Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
        TopBar(if (short) project.name else "", actions = actions)
        if (!short) header()
        if (bare) nothing()
        var height by remember { mutableIntStateOf(0) }
        Box(Modifier.weight(1f).onSizeChanged { height = it.height }.onGloballyPositioned { root = it.boundsInRoot().topLeft }) {
            Row(Modifier.fillMaxHeight().horizontalScroll(across, flingBehavior = rememberSnapFlingBehavior(snap)).padding(start = 12.dp, end = 12.dp, bottom = 8.dp), Arrangement.spacedBy(COLUMN_GAP)) {
                shownColumns.forEachIndexed { place, column -> key(column.key) {
                    val scroll = rememberScrollState()
                    DisposableEffect(column.key) {
                        scrolls[column.key] = scroll
                        onDispose { scrolls -= column.key; columnBounds -= column.key; listBounds -= column.key }
                    }
                    val aimed = held?.target?.first == column.key
                    val lifted = carried?.takeIf { it.key == column.key }
                    val latestPlace by rememberUpdatedState(place)
                    // The others make room for it.
                    val slid by animateFloatAsState(place.toFloat(), label = "place")
                    Column(Modifier.zIndex(if (lifted != null) 1f else 0f).offset { IntOffset(carried?.takeIf { it.key == column.key }?.let { strayed(it, latestPlace).roundToInt() } ?: ((slid - latestPlace) * step).roundToInt(), 0) }.then(if (lifted != null) Modifier.shadow(12.dp, shapes.large) else Modifier).width(width).onGloballyPositioned { columnBounds[column.key] = it.boundsInRoot() }.clip(shapes.large).background(if (aimed) tones.hover else tones.column)) {
                        // Holding the title moves the section.
                        Row(Modifier.then(if (column.section == null) Modifier else Modifier.pointerInput(column.key) {
                            fun end() {
                                carried = null
                                ui.space.setDragging(false)
                            }
                            detectDragGesturesAfterLongPress(
                                { offset ->
                                    val order = latest.filter { it.section != null }.map { it.key }
                                    val bounds = columnBounds[column.key]
                                    if (order.size < 2 || bounds == null) return@detectDragGesturesAfterLongPress
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    ui.space.setDragging(true)
                                    carried = Carried(column.key, order, side + latest.indexOfFirst { it.key == column.key } * step - across.value, bounds.left + offset.x)
                                },
                                {
                                    carried?.let { if (it.order != latest.filter { each -> each.section != null }.map { each -> each.key }) ui.actions.reorderSections(project.id, it.order) }
                                    end()
                                },
                                { end() },
                            ) { change, by ->
                                carried?.let {
                                    change.consume()
                                    it.at += by.x
                                    if (abs(it.shift) > viewConfiguration.touchSlop) it.moved = true
                                }
                            }
                        }).heightIn(min = 46.dp).padding(start = 14.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                            Heading(column.title ?: project.name, Modifier.weight(1f), if (column.tasks.isEmpty()) "" else "${column.tasks.size}", type.titleSmall)
                            if (column.section != null) IconButton(Symbol.More, "Section actions", size = 18.dp) { ui.sectionMenu(project, column.section) }
                        }
                        Column(Modifier.weight(1f, false).onGloballyPositioned { listBounds[column.key] = it.boundsInRoot() }.verticalScroll(scroll).padding(horizontal = 8.dp)) {
                            var inside by remember { mutableIntStateOf(0) }
                            Column(Modifier.onSizeChanged { inside = it.height }) {
                                val others = column.tasks.filter { it.id != held?.task?.id }
                                val gap: @Composable () -> Unit = { held?.let { Box(Modifier.padding(bottom = 7.dp).fillMaxWidth().height(with(density) { it.start.height.toDp() }).border(1.5.dp, tones.accent.copy(0.5f), shapes.medium)) } }
                                column.tasks.forEach { task ->
                                    val index = others.indexOf(task)
                                    if (aimed && held?.target?.second == index && index >= 0) gap()
                                    key(task.id) {
                                        // Stays part of the page while it is held, as it gets the touches.
                                        val away = held?.task?.id == task.id
                                        Box(
                                            // Without the space below it when it is away, or the others would move.
                                            Modifier.padding(bottom = if (away) 0.dp else 7.dp).onGloballyPositioned { if (held?.task?.id != task.id) cardBounds[task.id] = it.wholeBounds() }.then(if (away) Modifier.height(0.dp).alpha(0f) else Modifier).pointerInput(task.id) {
                                                detectDragGesturesAfterLongPress(
                                                    { offset ->
                                                        val bounds = cardBounds[task.id] ?: return@detectDragGesturesAfterLongPress
                                                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                                        ui.space.setDragging(true)
                                                        held = Held(ui.current.task(task.id) ?: task, bounds, bounds.topLeft + offset).also { it.target = column.key to latest.first { each -> each.key == column.key }.tasks.indexOfFirst { each -> each.id == task.id } }
                                                    },
                                                    {
                                                        held?.let { if (it.moved) drop(it) else ui.toggleSelected(task.id) }
                                                        held = null
                                                        ui.space.setDragging(false)
                                                    },
                                                    {
                                                        held = null
                                                        ui.space.setDragging(false)
                                                    },
                                                ) { change, by ->
                                                    change.consume()
                                                    held?.let {
                                                        it.at += by
                                                        if (it.shift.getDistance() > viewConfiguration.touchSlop) it.moved = true
                                                    }
                                                }
                                            },
                                        ) { CompositionLocalProvider(LocalList provides { latest.flatMap { each -> each.tasks.map { it.id } } }) { TaskRow(task, card = true, holds = true, hideDate = column.key == "today", held = away) } }
                                    }
                                }
                                if (aimed && held?.target?.second == others.size) gap()
                                if (column.completed.isNotEmpty()) CompletedInside(column.completed, completed?.tasks.orEmpty())
                            }
                            // The button to add a task is on top of the lowest part, so what is there can be scrolled out from under it.
                            val below = if (column.input != null) 50.dp else 0.dp
                            if (with(density) { inside.toDp() + 46.dp + below > height.toDp() - 8.dp - UNDER_BUTTON }) Spacer(Modifier.height(UNDER_BUTTON - below))
                        }
                        if (column.input != null) Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { ui.addTask(defaultsFor(project, column.input)) }.heightIn(min = 50.dp).padding(horizontal = 19.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                            Icon(Symbol.Plus, tones.muted, 21.dp)
                            Text("Add task", color = tones.muted, style = type.bodyLarge)
                        }
                    }
                } }
                Column(Modifier.width(200.dp), Arrangement.spacedBy(8.dp)) {
                    if (view.group == GroupBy.Section) Button("Add section", Modifier.fillMaxWidth(), Weight.Quiet, Symbol.Plus) { ui.addSection(project) }
                    if (archived > 0) ArchivedLink(project, archived)
                    if (hidden > 0) WaitingHint(hidden, Page.Project, project)
                    if (completed?.hasMore == true) Button("Older completed tasks", onClick = completed.more)
                    if (view.completed && completed == null) Button("Completed tasks", icon = Symbol.Done) { ui.open("/completed") }
                }
            }
            held?.let { current ->
                val place = current.start.topLeft + current.shift - root
                Box(Modifier.zIndex(1f).offset { IntOffset(place.x.roundToInt(), place.y.roundToInt()) }.width(with(density) { current.start.width.toDp() }).rotate(if (current.moved) 2f else 0f)) { TaskRow(current.task, card = true, lifted = true, holds = true) }
            }
        }
    }
}

private val COLUMN_GAP = 10.dp
/** How much of a board is next to the button to add a task, and the space above it. */
private val UNDER_BUTTON = 76.dp

/** Also of what is scrolled out of view, which has no place on screen. */
private fun LayoutCoordinates.wholeBounds() = Rect(positionInRoot(), size.toSize())

/** Columns end up at the side of the screen, instead of somewhere halfway. */
private class ColumnSnap(private val scroll: ScrollState, /** From one column to the next. */ private val step: Float) : SnapLayoutInfoProvider {
    private fun stop(index: Float) = (index * step).coerceIn(0f, scroll.maxValue.toFloat())
    fun nearest() = scroll.value.let { at -> listOf(stop(floor(at / step)), stop(ceil(at / step))).minBy { abs(it - at) } }

    // The last part of it is the snapping.
    override fun calculateApproachOffset(velocity: Float, decayOffset: Float) = (abs(decayOffset) - step).coerceAtLeast(0f) * sign(decayOffset)
    override fun calculateSnapOffset(velocity: Float): Float {
        val at = scroll.value
        return when {
            velocity > SLOW -> stop(floor(at / step) + 1)
            velocity < -SLOW -> stop(ceil(at / step) - 1)
            else -> nearest()
        } - at
    }
    private companion object {
        const val SLOW = 400f
    }
}

private fun defaultsFor(project: Project, input: JsonObject) = Defaults(
    project.id, input["section_id"].text, dueDate = input["due_date"].text, assigneeId = input["assignee_id"].text, priority = input["priority"]?.toString()?.toIntOrNull() ?: 4,
)

// Menus.

fun Ui.projectMenu(id: String) = sheet(project = { id }) { close ->
    val project = state.project(id) ?: return@sheet close()
    val state = state
    val owner = project.ownerId == state.me
    fun run(action: () -> Unit) {
        close()
        action()
    }
    Text(project.name, Modifier.padding(horizontal = 20.dp, vertical = 6.dp), style = type.titleMedium)
    Item("Add section", Symbol.Plus) { run {
        val view = state.viewOf(Page.Project, project)
        if (view.group != GroupBy.Section) actions.changeView(Page.Project, view.copy(group = GroupBy.Section), project)
        addSection(project)
    } }
    Item("Activity", Symbol.Clock) { run { open("/activity/$id") } }
    if (!project.isInbox) {
        Item(if (owner) "Share and guest links…" else "People…", Symbol.Users) { run { shareProject(id) } }
        Item(if (project.favorite) "Remove from favorites" else "Add to favorites", Symbol.Star, fill = project.favorite) { run { actions.update(project, jsonOf("favorite" to !project.favorite)) } }
        if (state.uses(Feature.Templates)) {
            Item("Add from a template…", Symbol.Plus) { run { useTemplate(into = id) } }
            Item("Save as template…", Symbol.Template) { run { saveTemplate(project = project) } }
        }
    }
    Item("Look…", Symbol.Palette) { run { editLook(id) } }
    if (project.isInbox) return@sheet
    Sep()
    Item("Edit", Symbol.Edit) { run { editProject(project) } }
    if (owner) {
        Item(if (project.archived) "Unarchive" else "Archive", Symbol.Archive) { run { actions.update(project, jsonOf("archived" to !project.archived)) } }
        Item("Delete", Symbol.Trash, danger = true) { run {
            ask("Delete ${quoted(project.name)}?", "Everything in it is deleted too${if (state.isShared(id)) ", for everyone in it" else ""}. You can only undo this right after.", "Delete project") {
                leave("/project/$id")
                actions.deleteWithUndo(project) { openProject(id) }
            }
        } }
    } else Item("Leave", Symbol.Logout, danger = true) { run {
        ask("Leave ${quoted(project.name)}?", "You need a new invite to get back in.", "Leave project") {
            leave("/project/$id")
            actions.removeMember(project, state.me)
        }
    } }
}

fun Ui.askName(title: String, value: String = "", button: String = "Save", hint: String = "Name", again: Boolean = false, done: (String) -> Unit) = sheet(title) { close ->
    var name by remember { mutableStateOf(value) }
    fun submit() {
        val typed = name.trim()
        if (typed.isEmpty()) return close()
        if (typed != value) done(typed)
        if (again) name = "" else close()
    }
    Row(Modifier.padding(sheetPadding).padding(bottom = 16.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
        Field(name, { name = it }, Modifier.weight(1f), hint = hint, max = 120, focus = true, onDone = ::submit)
        Button(button, kind = Weight.Primary, onClick = ::submit)
    }
}

/** At the end, or in front of another. Stays open for the next one. */
fun Ui.addSection(project: Project, before: String? = null) {
    askName("Add section", button = "Add", hint = "Section name", again = true) { name ->
        actions.addSection(project.id, name)
        if (before == null) return@askName
        val ids = current.data.sectionsOf(project.id).map { it.id }
        val added = ids.last()
        actions.reorderSections(project.id, ids.filter { it != added }.flatMap { if (it == before) listOf(added, it) else listOf(it) })
    }
}

private fun Ui.sectionMenu(project: Project, section: Section) = sheet(section.name, project = { project.id }) { close ->
    val state = state
    val ids = state.data.sectionsOf(project.id).map { it.id }
    val index = ids.indexOf(section.id)
    fun move(by: Int) {
        close()
        actions.reorderSections(project.id, ids.toMutableList().apply { add(index + by, removeAt(index)) })
    }
    Item("Rename", Symbol.Edit) { close(); askName("Rename section", section.name, hint = "Section name") { actions.renameSection(section, it) } }
    Item("Add section ${if (project.isBoard) "to the left" else "above"}", Symbol.Plus) { close(); addSection(project, section.id) }
    if (index > 0) Item(if (project.isBoard) "Move left" else "Move up", if (project.isBoard) Symbol.Left else Symbol.Up) { move(-1) }
    if (index in 0 until ids.lastIndex) Item(if (project.isBoard) "Move right" else "Move down", if (project.isBoard) Symbol.Right else Symbol.Down) { move(1) }
    if (project.id !in state.drafts) Item("Archive", Symbol.Archive) {
        close()
        actions.archiveSection(section, true)
        tell("“${section.name}” archived", "Undo") { actions.archiveSection(section, false) }
    }
    Item("Delete", Symbol.Trash, danger = true) { close(); askDeleteSection(section) }
}

private fun Ui.askDeleteSection(section: Section) {
    val count = current.data.tasks.count { it.sectionId == section.id && it.parentId == null && !it.isDone }
    ask("Delete the section ${quoted(section.name)}?", when (count) { 0 -> "Completed tasks in it go to the trash."; 1 -> "The open task in it goes to the trash, and so do completed ones."; else -> "The $count open tasks in it go to the trash, and so do completed ones." }, "Delete section") { actions.deleteSection(section) }
}
