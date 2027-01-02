// Tasks in lists.

package com.timvisee.wobbo.ui

import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.State
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import sh.calvin.reorderable.ReorderableItem
import sh.calvin.reorderable.ReorderableLazyListState
import sh.calvin.reorderable.rememberReorderableLazyListState
import kotlin.math.abs
import kotlin.math.roundToInt

@Composable
fun Check(task: Task, checked: Boolean, modifier: Modifier = Modifier, size: Dp = 23.dp, onClick: () -> Unit) {
    val tones = tones
    val haptics = LocalHapticFeedback.current
    val color = tones.priority(task.priority)
    val fill by animateFloatAsState(if (checked) 1f else 0f, spring(0.5f, 700f), label = "check")
    Box(
        modifier.size(44.dp).clickable(remember { MutableInteractionSource() }, ripple(false, 20.dp), role = Role.Checkbox) {
            haptics.performHapticFeedback(if (checked) HapticFeedbackType.ToggleOff else HapticFeedbackType.Confirm)
            onClick()
        }.semantics { toggleableState = ToggleableState(checked); contentDescription = if (task.isDone) "Reopen ${task.name}" else "Complete ${task.name}" },
        Alignment.Center,
    ) {
        Box(Modifier.size(size).background(if (task.priority < 4) color.copy(0.13f) else Color.Transparent, CircleShape).border(if (task.priority < 4) 2.dp else 1.7.dp, color, CircleShape), Alignment.Center) {
            Box(Modifier.size(size * fill.coerceIn(0f, 1.1f)).background(color, CircleShape))
            if (fill > 0.05f) Icon(Symbol.Check, tones.background, size * 0.64f * fill.coerceIn(0f, 1.1f))
        }
    }
}

/** A few words about a task, below its name. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Details(task: Task, showProject: Boolean, hideDate: Boolean, card: Boolean) {
    val state = state
    val tones = tones
    val today = state.today
    val until = if (!task.isDone && state.isWaiting(task)) state.waitText(task) else ""
    val held = if (task.isDone) 0 else state.waitingFor(task.id).size
    val ripe = if (task.isDone) null else ripeness(task.schedule, today)
    val due = task.dueDate?.let { if (!hideDate) formatSchedule(task.schedule, today) else task.dueTime?.let { formatTime(it) } }.orEmpty()
    val children = if (card) state.subtasksOf(task.id) else emptyList()
    val where = if (showProject) state.project(task.projectId) else null
    if (due.isEmpty() && (task.recurrence == null || !hideDate) && ripe == null && children.isEmpty() && task.commentCount == 0 && task.labels.isEmpty() && where == null && until.isEmpty() && held == 0) return
    // Along with the text.
    val size = with(LocalDensity.current) { 13.sp.toDp() }
    @Composable
    fun Detail(text: String, color: Color = tones.muted, icon: Symbol? = null, lead: (@Composable () -> Unit)? = null, end: Symbol? = null, about: String? = null) = Row(if (about != null) Modifier.semantics { contentDescription = about } else Modifier, horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (lead != null) lead()
        if (icon != null) Icon(icon, color, size)
        if (text.isNotEmpty()) Text(text, color = color, style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (end != null) Icon(end, color, size)
    }
    FlowRow(Modifier.padding(top = 2.dp), Arrangement.spacedBy(11.dp), Arrangement.spacedBy(2.dp)) {
        if (until.isNotEmpty()) Detail("Waiting $until", icon = Symbol.Wait)
        if (ripe != null) Detail(describeRipeness(task, today, true), lead = { RipenessBar(ripe) })
        else if (due.isNotEmpty() || (task.recurrence != null && hideDate)) {
            val date = task.dueDate!!
            val color = if (task.isDone || task.isFlexible) tones.muted else if (date < today) tones.overdue else if (date == today) tones.today else if (date == addDays(today, 1)) tones.tomorrow else tones.muted
            Detail(due, color, Symbol.Calendar.takeIf { !hideDate }, end = Symbol.Repeat.takeIf { task.recurrence != null }, about = if (task.recurrence != null) "$due, repeats".removePrefix(", ") else null)
        }
        if (children.isNotEmpty()) Detail("${children.count { it.isDone }}/${children.size}", icon = Symbol.Subtasks, about = "${children.count { it.isDone }} of ${children.size} subtasks done")
        if (held > 0) Detail("$held waiting for this", icon = Symbol.Wait)
        if (task.commentCount > 0) Detail("${task.commentCount}", icon = Symbol.Comment, about = if (task.commentCount == 1) "1 comment" else "${task.commentCount} comments")
        for (label in task.labels) Detail("@$label", labelColor(label))
        if (where != null) Detail(where.name, lead = { if (where.look?.emoji != null && state.settings.looks) Text(where.look.emoji, style = type.bodySmall) else Dot(colorNamed(where.color), 8.dp) })
    }
}

/** How far to swipe before letting go does something. */
private val SWIPE = 76.dp

/** The tasks that are listed around one, to open the next one from there. */
val LocalList = staticCompositionLocalOf<() -> List<String>> { { emptyList() } }

@Composable
fun TaskRow(
    task: Task, modifier: Modifier = Modifier, showProject: Boolean = false, hideDate: Boolean = false, card: Boolean = false, level: Int = 0, unfolded: Boolean? = null, lifted: Boolean = false,
    /** Holding the row does something else already. */
    holds: Boolean = false, /** What to do instead of dragging. */ moves: List<Pair<String, () -> Unit>> = emptyList(), last: Boolean = false, /** Being held, so letting go isn't a tap. */ held: Boolean = lifted,
) {
    val style = LocalStyle.current
    val own = style.tasks
    if (own != null) Surface(own) { TaskRowContent(task, modifier, showProject, hideDate, card, level, unfolded, lifted, holds, moves, true, held) }
    else TaskRowContent(task, modifier, showProject, hideDate, card, level, unfolded, lifted, holds, moves, last || style.taskStyle != null, held)
}

@Composable
private fun TaskRowContent(task: Task, modifier: Modifier, showProject: Boolean, hideDate: Boolean, card: Boolean, level: Int, unfolded: Boolean?, lifted: Boolean, holds: Boolean, moves: List<Pair<String, () -> Unit>>, noLine: Boolean, held: Boolean) {
    val ui = ui
    val state = state
    val tones = tones
    val style = LocalStyle.current
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val completing = task.id in ui.completing
    val selected = task.id in ui.selection
    val waiting = !task.isDone && state.isWaiting(task)
    val children = state.subtasksOf(task.id)
    val framed = card || style.taskStyle == "cards" || style.tasks != null

    var shift by remember { mutableFloatStateOf(0f) }
    var sliding by remember { mutableStateOf<Job?>(null) }
    var width by remember { mutableIntStateOf(1) }
    var armed by remember { mutableStateOf(false) }
    val reach = with(LocalDensity.current) { SWIPE.toPx() }
    /** Only another swipe stops this, or the task would stay halfway. */
    fun slide(to: Float, how: AnimationSpec<Float> = spring(0.8f, 500f)) {
        sliding?.cancel()
        sliding = scope.launch { animate(shift, to, animationSpec = how) { value, _ -> shift = value } }
    }
    // Taken back while it was off the screen.
    LaunchedEffect(completing) {
        if (completing || shift == 0f) return@LaunchedEffect
        armed = false
        slide(0f)
    }
    val around = LocalList.current
    fun open() = if (ui.selection.isNotEmpty() && !task.isDone) ui.toggleSelected(task.id) else ui.openTask(task.id, around())
    fun schedule() = ui.schedule(listOf(task))

    val fresh by animateFloatAsState(if (task.id in ui.fresh) 1f else 0f, tween(500), label = "fresh")
    val base = if (framed) tones.raised.takeIf { style.tasks == null } ?: tones.background else tones.background
    val background by animateColorAsState(if (selected) tones.accentSoft else if (lifted) tones.raised else base, label = "row")
    val shape = if (framed || lifted) shapes.medium else androidx.compose.ui.graphics.RectangleShape

    Box(modifier.fillMaxWidth().padding(start = (level * 24).dp).then(if (framed && !card) Modifier.padding(horizontal = 14.dp, vertical = 3.dp) else Modifier).onSizeChanged { width = it.width }) {
        if (shift != 0f) Row(
            Modifier.matchParentSize().clip(shape).background(if (shift > 0) (if (armed) tones.accent else tones.accentSoft) else if (armed) tones.soon else tones.hover).padding(horizontal = 20.dp),
            if (shift > 0) Arrangement.Start else Arrangement.End, Alignment.CenterVertically,
        ) {
            val color = if (!armed) tones.muted else if (shift > 0) tones.onAccent else tones.background
            Icon(if (shift > 0) Symbol.Check else Symbol.Calendar, color, 23.dp)
        }
        Row(
            Modifier.fillMaxWidth().offset { IntOffset(shift.roundToInt(), 0) }.then(if (lifted) Modifier.shadow(10.dp, shape) else Modifier).clip(shape).background(background)
                .then(if (fresh > 0) Modifier.background(tones.accentSoft.copy(fresh)) else Modifier)
                .then(if (framed) Modifier.border(1.dp, if (selected) tones.accent else tones.line, shape) else Modifier)
                .draggable(
                    rememberDraggableState { by ->
                        sliding?.cancel()
                        // Heavier once it is far enough.
                        shift += if (abs(shift) > reach && by * shift > 0) by * 0.55f else by
                        val now = abs(shift) > reach
                        if (now != armed) {
                            armed = now
                            haptics.performHapticFeedback(if (now) HapticFeedbackType.GestureThresholdActivate else HapticFeedbackType.SegmentTick)
                        }
                    },
                    Orientation.Horizontal, enabled = !task.isDone && !card && !completing && ui.selection.isEmpty() && !lifted,
                    onDragStopped = {
                        val chosen = armed
                        // Keeps its color while it slides away.
                        armed = chosen && shift > 0
                        if (armed) {
                            haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                            ui.toggle(task)
                            slide(width.toFloat(), tween(180))
                        } else {
                            slide(0f)
                            if (chosen) schedule()
                        }
                    },
                )
                .then(
                    if (holds || task.isDone) Modifier.clickable(!held) { open() }
                    else Modifier.combinedClickable(onLongClickLabel = "Select", onLongClick = { ui.toggleSelected(task.id) }) { open() },
                )
                .semantics {
                    if (ui.selection.isNotEmpty()) this.selected = selected
                    // This is said instead of whether it's selected.
                    if (task.priority < 4) stateDescription = (if (selected) "Selected. " else "") + "Priority: ${PRIORITY_NAMES[task.priority]}"
                    if (!task.isDone) customActions = listOf(
                        CustomAccessibilityAction("Schedule") { schedule(); true }, CustomAccessibilityAction("More actions") { ui.taskMenu(task); true }, CustomAccessibilityAction("Select") { ui.toggleSelected(task.id); true },
                    ) + moves.map { (name, move) -> CustomAccessibilityAction(name) { move(); true } }
                }
                .padding(start = if (framed) 2.dp else 8.dp, end = if (framed) 10.dp else 18.dp).alpha(if (waiting) 0.62f else 1f),
        ) {
            // The circle goes next to the middle of the capitals on the first line, whatever the size of the text.
            val middle = with(LocalDensity.current) { (type.bodyLarge.fontSize * 0.355f).roundToPx() }
            Check(task, completing || task.isDone, Modifier.alignBy { it.measuredHeight / 2 + middle }) { ui.toggle(task) }
            Column(Modifier.weight(1f).alignBy(FirstBaseline).padding(vertical = style.rowPadding.dp)) {
                val done = completing || task.isDone
                TaskName(task.content, style = type.bodyLarge, color = if (done) tones.muted else tones.text, maxLines = if (card) 6 else 4, struck = done)
                val summary = remember(task.description) { summaryOf(task.description) }
                if (summary.isNotEmpty()) Linked(summary, color = tones.muted, style = type.bodySmall, maxLines = 1)
                Details(task, showProject, hideDate, card)
            }
            if (unfolded != null && children.isNotEmpty()) Row(
                Modifier.align(Alignment.CenterVertically).clip(shapes.small).clickable(role = Role.Button) { ui.unfold(task.id, !unfolded) }.semantics { contentDescription = "Subtasks, ${children.count { it.isDone }} of ${children.size} done"; stateDescription = if (unfolded) "Unfolded" else "Folded" }.padding(8.dp),
                Arrangement.spacedBy(3.dp), Alignment.CenterVertically,
            ) {
                Small("${children.count { it.isDone }}/${children.size}")
                val turned by animateFloatAsState(if (unfolded) 180f else 0f, label = "fold")
                Icon(Symbol.Down, tones.muted, 14.dp, modifier = Modifier.rotate(turned))
            }
            val assignee = state.data.members[task.projectId]?.find { it.id == task.assigneeId }
            if (assignee != null && state.isShared(task.projectId)) Box(Modifier.align(Alignment.CenterVertically).padding(start = 8.dp)) {
                Avatar(assignee.id, assignee.name)
                if (nextTurn(task, state.membersOf(task.projectId)) != null) Box(Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).size(14.dp).background(tones.background, CircleShape), Alignment.Center) { Icon(Symbol.Repeat, tones.muted, 11.dp) }
            }
        }
        if (!noLine && !framed && !lifted) Line(Modifier.align(Alignment.BottomCenter).padding(start = 52.dp))
    }
}

fun Ui.schedule(tasks: List<Task>, done: () -> Unit = {}) {
    val common = tasks.map { it.schedule }.distinct().singleOrNull() ?: Schedule(
        tasks.map { it.dueDate }.distinct().singleOrNull(), tasks.map { it.dueTime }.distinct().singleOrNull(), tasks.map { it.recurrence }.distinct().singleOrNull(),
    )
    pickDate(common, tasks.any { it.dueDate != null }) { change ->
        reschedule(tasks.map { it.id }, change)
        done()
    }
}

fun Ui.reschedule(ids: List<String>, change: (Schedule) -> Schedule) {
    val tasks = ids.mapNotNull(current::task)
    actions.update(tasks, "rescheduled") { json.encodeToJsonElement(Schedule.serializer(), change(it.schedule)) as kotlinx.serialization.json.JsonObject }
}

// Lists that are made of groups. Tasks can be dragged within and between those.

/** Gets the new order, the task that was dragged, and the rest of the selection that came along. */
typealias Drop = (ids: List<String>, moved: Task, others: List<Task>) -> Unit

/** The rest of the selection comes along, right below the one that was dragged. */
fun Drop.withSelected(ui: Ui, ids: List<String>, moved: Task) {
    val others = if (moved.id !in ui.selection) emptyList() else ui.selected(ui.current).filter { it.id != moved.id }.sortedWith(byPosition)
    val along = others.filter { it.parentId == moved.parentId }.map { it.id }
    invoke(ids.filter { it !in along }.flatMap { if (it == moved.id) listOf(it) + along else listOf(it) }, moved, others)
    if (moved.id in ui.selection) ui.clearSelection()
}

class Group(    val key: String, val tasks: List<Task>, val showProject: Boolean = false, val hideDate: Boolean = false, /** Show this many at first. */ val most: Int = Int.MAX_VALUE,
    val header: (@Composable () -> Unit)? = null, val footer: (@Composable () -> Unit)? = null,
    /** Whether the order is their own. */
    val ordered: Boolean = false,
    /** Gets the new order after a drop in this group. */
    val drop: Drop? = null,
)

private sealed interface Row {
    val key: String
    val group: Group

    class Head(override val group: Group) : Row { override val key = "${group.key}:head" }
    class Item(override val group: Group, val task: Task, val level: Int, val unfolded: Boolean?, val last: Boolean, override val key: String) : Row
    class More(override val group: Group, val count: Int) : Row { override val key = "${group.key}:more" }
    /** Subtasks that are left out as they wait. */
    class Hidden(override val group: Group, val count: Int, val level: Int, override val key: String) : Row
    class Foot(override val group: Group) : Row { override val key = "${group.key}:foot" }
}

class Groups internal constructor(private val ui: Ui, internal val order: ReorderableLazyListState, private val rows: () -> List<Any>, private val dragging: MutableState<List<Any>?>, private val moved: MutableState<Boolean>) {
    internal fun start(id: String) {
        moved.value = false
        ui.space.setDragging(true)
        // Its subtasks come along, so they are out of the way.
        dragging.value = rows().filter { row -> !(row is Row.Item && row.level > 0 && "/$id/" in row.key) && !(row is Row.Hidden && "/$id/" in row.key) }
    }

    /** For those who can't drag. */
    internal fun moves(row: Any): List<Pair<String, () -> Unit>> {
        val (group, task) = (row as Row.Item).let { it.group to it.task }
        val at = group.tasks.indexOfFirst { it.id == task.id }
        if (!group.ordered || at < 0) return emptyList()
        fun to(next: Int): () -> Unit = { group.drop?.invoke(group.tasks.map { it.id }.toMutableList().apply { add(next, removeAt(at)) }, task, emptyList()) }
        return listOfNotNull(if (at > 0) "Move up" to to(at - 1) else null, if (at < group.tasks.lastIndex) "Move down" to to(at + 1) else null)
    }

    internal fun stop(id: String) {
        val list = dragging.value.orEmpty()
        dragging.value = null
        ui.space.setDragging(false)
        // Only held, without going anywhere.
        if (!moved.value) return ui.toggleSelected(id)
        val at = list.indexOfFirst { it is Row.Item && it.level == 0 && it.task.id == id }
        val item = list.getOrNull(at) as? Row.Item ?: return
        val head = list.subList(0, at).lastOrNull { it is Row.Head } as Row.Head?
        val group = head?.group ?: (list.firstOrNull { it is Row.Item && it !== item } as Row.Item?)?.group ?: return
        val start = head?.let(list::indexOf) ?: -1
        val within = list.drop(start + 1).takeWhile { it !is Row.Head }.filterIsInstance<Row.Item>().filter { it.level == 0 }.map { it.task.id }
        // With those that aren't shown yet.
        group.drop?.withSelected(ui, within + group.tasks.map { it.id }.filter { it !in within && it != id }, item.task)
    }
}

private fun rowsOf(groups: List<Group>, state: State, ui: Ui, showWaiting: Boolean, more: Set<String>): List<Row> = buildList {
    for (group in groups) {
        if (group.header != null) add(Row.Head(group))
        fun add(tasks: List<Task>, level: Int, path: String) {
            tasks.forEachIndexed { i, task ->
                val children = state.subtasksOf(task.id)
                // Lists that mix projects are about what to do next, so keep those short.
                val unfolded = if (children.isEmpty()) null else ui.unfolded[task.id] ?: when (state.settings.subtasks) { "shown" -> true; "folded" -> false; else -> !group.showProject }
                val key = "$path/${task.id}/"
                add(Row.Item(group, task, level, unfolded, i == tasks.lastIndex && level == 0, key))
                if (unfolded != true || level > MAX_LEVELS) return@forEachIndexed
                val open = children.filter { !it.isDone }
                val shown = if (showWaiting || state.isWaiting(task)) open else open.filter { !state.isWaiting(it) }
                add(shown, level + 1, key)
                if (shown.size < open.size) add(Row.Hidden(group, open.size - shown.size, level + 1, "$key:waiting"))
            }
        }
        val shown = if (group.key in more || group.tasks.size <= group.most + 1) group.tasks else group.tasks.take(group.most)
        add(shown, 0, group.key)
        if (shown.size < group.tasks.size) add(Row.More(group, group.tasks.size - shown.size))
        if (group.footer != null) add(Row.Foot(group))
    }
}

/** Shows groups in a list. Put the result of this in [LazyListScope.groups]. */
@Composable
fun rememberGroups(list: LazyListState, groups: List<Group>, showWaiting: Boolean = false): GroupList {
    val ui = ui
    val state = state
    val haptics = LocalHapticFeedback.current
    var more by rememberSaveable { mutableStateOf(emptyList<String>()) }
    val rows = remember(groups, state, showWaiting, ui.unfolded.toMap(), more) { rowsOf(groups, state, ui, showWaiting, more.toSet()) }
    val latest = rememberUpdatedState(rows)
    val dragging = remember { mutableStateOf<List<Any>?>(null) }
    val moved = remember { mutableStateOf(false) }
    val order = rememberReorderableLazyListState(list) { from, to ->
        val current = dragging.value ?: return@rememberReorderableLazyListState
        val start = current.indexOfFirst { (it as Row).key == from.key }
        val end = current.indexOfFirst { (it as Row).key == to.key }
        // Everything is below the first title.
        if (start < 0 || end < 0 || (end == 0 && current[0] is Row.Head)) return@rememberReorderableLazyListState
        dragging.value = current.toMutableList().apply { add(end, removeAt(start)) }
        moved.value = true
        haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
    }
    val control = remember(order) { Groups(ui, order, { latest.value }, dragging, moved) }
    // The page can go away while something is being held.
    DisposableEffect(Unit) { onDispose { if (dragging.value != null) ui.space.setDragging(false) } }
    @Suppress("UNCHECKED_CAST")
    return GroupList((dragging.value as List<Row>?) ?: rows, control) { more += it }
}

class GroupList internal constructor(private val rows: List<Any>, internal val control: Groups, internal val showMore: (String) -> Unit) {
    val isEmpty get() = rows.none { it is Row.Item }
    fun indexOf(key: String) = rows.indexOfFirst { (it as Row).key == key }

    internal fun into(scope: LazyListScope) = with(scope) {
        items(rows.size, { (rows[it] as Row).key }, { rows[it]::class.simpleName }) { index ->
            when (val row = rows[index] as Row) {
                // Also these, to go to a day or section without any tasks.
                is Row.Head -> ReorderableItem(control.order, row.key) { row.group.header!!() }
                is Row.Foot -> ReorderableItem(control.order, row.key) { row.group.footer!!() }
                is Row.More -> TextLink("${row.count} more", Modifier.animateItem().padding(start = 46.dp)) { showMore(row.group.key) }
                is Row.Hidden -> Small("${row.count} waiting", Modifier.animateItem().padding(start = (row.level * 24 + 52).dp, top = 5.dp, bottom = 7.dp))
                is Row.Item -> CompositionLocalProvider(LocalList provides { rows.filterIsInstance<Row.Item>().map { it.task.id } }) { TaskItem(row) }
            }
        }
    }

    @Composable
    private fun LazyItemScope.TaskItem(row: Row.Item) {
        val haptics = LocalHapticFeedback.current
        if (row.level > 0 || row.group.drop == null || row.task.isDone) {
            return TaskRow(row.task, Modifier.animateItem(), row.group.showProject && row.level == 0, row.group.hideDate && row.level == 0, level = row.level, unfolded = row.unfolded, last = row.last)
        }
        ReorderableItem(control.order, row.key) { lifted ->
            val handle = Modifier.longPressDraggableHandle(
                onDragStarted = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    control.start(row.task.id)
                },
                onDragStopped = { control.stop(row.task.id) },
            )
            TaskRow(row.task, handle, row.group.showProject, row.group.hideDate, unfolded = row.unfolded, lifted = lifted, holds = true, moves = control.moves(row), last = row.last)
        }
    }
}

fun LazyListScope.groups(list: GroupList) = list.into(this)

// What can be done with tasks.

/** The menu of a task, or of all that are selected. */
fun Ui.taskMenu(task: Task) = sheet(task.name, project = { current.task(task.id)?.projectId ?: task.projectId }) { close ->
    val state = state
    val current = state.task(task.id) ?: task
    val next = nextTurn(current, state.membersOf(current.projectId))
    fun run(action: () -> Unit) {
        close()
        action()
    }
    Row(Modifier.padding(horizontal = 20.dp, vertical = 4.dp).height(IntrinsicSize.Min), Arrangement.spacedBy(8.dp)) {
        for ((name, date, icon) in listOf(Triple("Today", state.today, Symbol.Today), Triple("Tomorrow", addDays(state.today, 1), Symbol.Tomorrow), Triple("Next week", nextWeek(state.today), Symbol.Week))) {
            QuickDate(name, format(date, "EEEd"), icon, current.dueDate == date, Modifier.weight(1f).fillMaxHeight()) { run { actions.update(listOf(current), "rescheduled") { jsonOf("due_date" to date) } } }
        }
        QuickDate("Other", "", Symbol.Calendar, false, Modifier.weight(1f).fillMaxHeight()) { run { schedule(listOf(current)) } }
    }
    Row(Modifier.padding(horizontal = 20.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
        for (level in 1..4) QuickDate(PRIORITY_NAMES[level], "", Symbol.Flag, current.priority == level, Modifier.weight(1f)) { run { actions.update(current, jsonOf("priority" to level)) } }
    }
    Sep()
    TaskMenuItems(current, next, ::run)
}

@Composable
fun TaskMenuItems(task: Task, next: Member?, run: (() -> Unit) -> Unit) {
    val ui = ui
    val state = state
    if (task.recurrence != null && !task.isDone) Item("Complete for good", Symbol.Done, about = "It won’t repeat after this") { run { ui.actions.completeForever(task) } }
    if (next != null && task.assigneeId != null) Item(if (task.assigneeId == state.me) "Skip my turn" else "Skip this turn", Symbol.Right, end = "then ${next.name}") { run { ui.actions.skipTurn(task) } }
    if (state.isShared(task.projectId)) Item(if (next != null || state.uses(Feature.Chores)) "Assign or take turns…" else "Assign to…", Symbol.User) { run { ui.assign(task) } }
    if (!task.isDone && (state.uses(Feature.Waiting) || state.isWaiting(task))) Item("Wait until…", Symbol.Wait) { run { ui.pickWait(listOf(task)) } }
    Item("Move to…", Symbol.Move) { run { ui.pickProject(task.projectId, task.sectionId) { project, section -> ui.actions.move(listOf(task), project, section) } } }
    // Only where the order is their own.
    val place = state.project(task.projectId)
    if (!task.isDone && place != null && (task.parentId != null || state.viewOf(Page.Project, place).let { it.sort == Sort.Manual && it.group in listOf(GroupBy.Section, GroupBy.None) })) Item("Add task above", Symbol.Plus) {
        run { ui.addTask(Defaults(task.projectId, task.sectionId, task.parentId, before = task.id)) }
    }
    Item("Duplicate", Symbol.Copy) { run { ui.markFresh(listOf(ui.actions.duplicate(task))) } }
    if (task.parentId != null) Item("Make a task of its own", Symbol.Subtasks) { run { ui.actions.update(task, jsonOf("parent_id" to null)) } }
    Item("Copy link", Symbol.Link) { run { ui.copy("${ui.space.account.server}/today?task=${task.id}", "Link copied") } }
    if (state.uses(Feature.Templates)) Item("Save as template…", Symbol.Template) { run { ui.saveTemplate(task = task) } }
    Sep()
    Item("Delete", Symbol.Trash, danger = true) { run { ui.delete(listOf(task)) } }
}

fun Ui.assign(task: Task) = pickTurns(task, { actions.update(task, jsonOf("assignee_id" to it)) }, { turns, repeat -> actions.setTurns(task, turns, repeat) }) { actions.skipTurn(task) }

/** What can be done with the selected tasks. */
@Composable
fun SelectionBar(modifier: Modifier = Modifier) {
    val ui = ui
    val state = state
    val tones = tones
    val tasks = ui.selected(state)
    LaunchedEffect(tasks.isEmpty()) { if (tasks.isEmpty()) ui.clearSelection() }
    fun finish(action: () -> Unit) {
        action()
        ui.clearSelection()
    }
    Row(modifier.fillMaxWidth().background(tones.raised).navigationBarsPadding().height(64.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(Symbol.Close, "Clear selection") { ui.clearSelection() }
        Text("${tasks.size}", Modifier.weight(1f).semantics { contentDescription = "${tasks.size} selected" }, style = type.titleMedium)
        IconButton(Symbol.Check, "Complete", color = tones.text) { finish { ui.actions.complete(tasks) } }
        IconButton(Symbol.Calendar, "Date", color = tones.text) { ui.schedule(tasks) { ui.clearSelection() } }
        IconButton(Symbol.Flag, "Priority", color = tones.text) { ui.pickPriority(tasks.map { it.priority }.distinct().singleOrNull() ?: 0) { level -> finish { ui.actions.update(tasks, "changed") { jsonOf("priority" to level) } } } }
        IconButton(Symbol.Move, "Move to", color = tones.text) {
            ui.pickProject(tasks.map { it.projectId }.distinct().singleOrNull(), tasks.map { it.sectionId }.distinct().singleOrNull()) { project, section -> finish { ui.actions.move(tasks, project, section) } }
        }
        IconButton(Symbol.Trash, "Delete", color = tones.text) { finish { ui.delete(tasks) } }
        IconButton(Symbol.More, "More", color = tones.text) {
            // All that can be done with a task, when it's only one.
            val single = tasks.singleOrNull()
            ui.sheet(single?.name ?: "${tasks.size} selected tasks") { close ->
                val labels = tasks.map { it.labels.toSet() }.reduceOrNull { a, b -> a intersect b }.orEmpty().toList()
                Item("Labels…", Symbol.Label) {
                    close()
                    var before = labels
                    ui.pickLabels(labels) { next ->
                        val (added, removed) = (next - before.toSet()) to (before - next.toSet())
                        before = next
                        ui.actions.update(tasks.mapNotNull { ui.current.task(it.id) }) { jsonOf("labels" to ((it.labels + added).distinct() - removed.toSet())) }
                    }
                }
                if (single != null) {
                    val current = state.task(single.id) ?: single
                    TaskMenuItems(current, nextTurn(current, state.membersOf(current.projectId))) { action ->
                        close()
                        finish(action)
                    }
                    return@sheet
                }
                val project = tasks.map { it.projectId }.distinct().singleOrNull()
                if (project != null && state.isShared(project)) Item("Assign to…", Symbol.User) { close(); ui.pickPerson(project, null) { id -> finish { ui.actions.update(tasks, "assigned") { jsonOf("assignee_id" to id) } } } }
                if (state.uses(Feature.Waiting)) Item("Wait until…", Symbol.Wait) { close(); ui.pickWait(tasks) { ui.clearSelection() } }
            }
        }
    }
}
