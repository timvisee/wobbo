// Go through what is due one task at a time, to end up with a day that fits. See
// `Plan.svelte` and `plan.svelte.ts` on the website.

package com.timvisee.wobbo.ui

import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.delay
import kotlinx.coroutines.CancellationException
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.State
import kotlin.math.abs
import kotlin.math.sign
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject

private class Decision(val id: String, val reason: Reason, /** What it was before, to go back. */ val before: Task, val completed: (() -> Unit)?, val today: Boolean)

/** As many as fit with the other settings. More than that is hardly a plan. */
private const val MAX_ORDERED = 50

/** This visit. The choices themselves are saved right away, in the tasks. */
@Stable
class Planning(private val ui: Ui) {
    private var date = ""
    private var decisions by mutableStateOf<List<Decision>>(emptyList())
    private var finished by mutableStateOf(false)

    /** Start, or continue when that was today. */
    fun open() {
        if (date == ui.current.today) return
        date = ui.current.today
        decisions = emptyList()
        finished = ui.current.plannedOrder != null
    }

    class Progress(val current: ToPlan?, val next: Int, val number: Int, val total: Int, val canGoBack: Boolean)

    /** Completing it was undone in the message about it. */
    private fun takenBack(decision: Decision, state: State) = decision.completed != null && state.task(decision.id)?.let { !it.isDone && it.dueDate == decision.before.dueDate } == true

    fun progress(state: State): Progress {
        val made = decisions.filter { !takenBack(it, state) }
        val decided = made.map { it.id }.toSet()
        val left = state.toPlan.filter { it.task.id !in decided }
        val suggestions = left.filter { it.reason.isSuggestion }.take((SUGGESTIONS - made.count { it.reason.isSuggestion }).coerceAtLeast(0))
        val todo = if (finished) emptyList() else left.filter { !it.reason.isSuggestion } + suggestions
        return Progress(todo.firstOrNull(), todo.size - 1, made.size + 1, made.size + todo.size, made.isNotEmpty())
    }

    /** What is for today, without what others are going to do. */
    fun myDay(state: State): List<Task> = state.todaysTasks(chosen = decisions.filter { it.today }.map { it.id }.toSet()).filter { !isForOther(it, state.me) }

    /** Tasks that were chosen for today so far, or all of them in the end. */
    fun chosen(state: State): Int {
        val undecided = if (finished) emptySet() else state.toPlan.map { it.task.id }.toSet() - decisions.map { it.id }.toSet()
        return myDay(state).count { it.id !in undecided }
    }

    private fun decide(item: ToPlan, completed: (() -> Unit)? = null, today: Boolean = false) {
        decisions = decisions.filter { it.id != item.task.id } + Decision(item.task.id, item.reason, item.task, completed, today)
    }
    /**
     * Finish once every task had its turn. Not while the latest tasks are still on their
     * way, as what this device remembers may not be all of it.
     */
    fun finishWhenDone(latest: Boolean) {
        if (latest && !finished && decisions.isNotEmpty() && progress(ui.current).current == null) finish()
    }

    /** Change the date of a task, or keep what it has. */
    fun choose(item: ToPlan, input: JsonObject = JsonObject(emptyMap())) {
        val today = input["due_date"].text == ui.current.today
        decide(item, today = today)
        // Now is as good a time as its date, which tells how long it has been.
        val task = item.task
        val now = jsonOf("due_date" to task.dueDate, "due_time" to task.dueTime, "recurrence" to task.recurrence, "wait_until" to task.waitUntil)
        val changes = JsonObject(input.filter { (key, value) -> value != now[key] && !(today && task.isFlexible && key == "due_date") })
        if (changes.isNotEmpty()) ui.actions.update(task, changes)
    }

    fun skipTo(task: Task) = if (task.recurrence != null && task.dueDate != null) nextOccurrence(task.recurrence, task.dueDate, ui.current.today) else null

    /** Not this time: leave out this occurrence, or take off the date. */
    fun letGo(item: ToPlan) {
        val task = item.task
        val next = skipTo(task) ?: return choose(item, jsonOf("due_date" to null, "due_time" to null, "recurrence" to null))
        // The rest moves along just like when it's completed.
        choose(item, jsonOf("due_date" to next, "recurrence" to ruleAfter(task.recurrence!!, task.dueDate!!, next), "wait_until" to movedAlong(task.waitUntil, task.dueDate, next)))
    }

    fun complete(item: ToPlan) {
        decide(item, ui.actions.complete(listOf(item.task)))
    }

    fun goBack() {
        finished = false
        val last = decisions.lastOrNull { !takenBack(it, ui.current) }
        decisions = if (last == null) emptyList() else decisions.take(decisions.indexOf(last))
        if (last == null) return
        if (last.completed != null) return last.completed.invoke()
        val task = ui.current.task(last.id) ?: return
        val before = last.before
        if (task.schedule != before.schedule || task.waitUntil != before.waitUntil) ui.actions.update(task, jsonOf("due_date" to before.dueDate, "due_time" to before.dueTime, "recurrence" to before.recurrence, "wait_until" to before.waitUntil))
    }

    fun finish() {
        finished = true
        saveOrder(myDay(ui.current).map { it.id })
    }
    fun again() {
        decisions = emptyList()
        finished = false
    }
    fun saveOrder(ids: List<String>) = ui.actions.updateSettings("planned" to jsonOf("date" to ui.current.today, "ids" to ids.take(MAX_ORDERED)))
}

private class Choice(val name: String, val hint: String, val icon: Symbol, val run: () -> Unit)

@Composable
fun hourNow(): Float = now().let { localTime(it).split(':').let { (hour, minute) -> hour.toInt() + minute.toInt() / 60f } }

@Composable
fun PlanPage() {
    val ui = ui
    val state = state
    val tones = tones
    val planning = ui.planning
    // Also when the next day starts while this is open.
    remember(state.today) {
        planning.open()
        true
    }
    val today = state.today
    val hour = hourNow()
    val progress = planning.progress(state)
    val current = progress.current
    val connection by ui.space.connection.collectAsState()
    val latest = connection.loaded || !connection.online
    LaunchedEffect(current == null, latest, progress.number) { planning.finishWhenDone(latest) }
    var backwards by remember { mutableStateOf(false) }
    /** A card was swiped away, and slides off by itself. */
    var thrown by remember { mutableStateOf(false) }
    val haptics = LocalHapticFeedback.current
    fun act(back: Boolean = false, swiped: Boolean = false, run: () -> Unit) {
        // Nothing else while one is on its way.
        if (thrown && !swiped) return
        backwards = back
        haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
        run()
    }
    val (stats) = loaded("/stats?days=70", Stats.serializer(), 200)
    val completed = remember(stats) { stats?.recent.orEmpty().map { localDate(it.at) } }
    val planned = planning.chosen(state)
    val done = completed.count { it == today }
    val pace = remember(completed, today) { usualPace(completed, today) }
    val fullness = describeDay(planned, done, pace)
    val day = planning.myDay(state)
    val list = rememberLazyListState()
    val groups = rememberGroups(list, if (current == null) listOf(Group("day", day, true, true, drop = { ids, _, _ -> planning.saveOrder(ids) }, ordered = true)) else emptyList())

    val screen = LocalConfiguration.current
    val isLow = screen.screenHeightDp < 480
    val around = sides()
    val bar = WindowInsets.statusBars.getTop(LocalDensity.current) + with(LocalDensity.current) { 50.dp.roundToPx() }
    /** Only the page itself is below the bar at the top. */
    val isPast by remember(bar) { derivedStateOf { list.layoutInfo.visibleItemsInfo.firstOrNull().let { it != null && (it.key != "top" || it.offset + it.size < bar) } } }
    if (!isPast) StatusBarOn(Light.at(hour))
    Box(Modifier.fillMaxSize().background(tones.background)) {
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(around, 0.dp, around, 30.dp)) {
            item("top") {
                // The card lies over the hills. The list of the day stays below them.
                val over = if (current == null) (-22).dp else if (isLow) 20.dp else 46.dp
                Box(Modifier.layout { measurable, constraints ->
                    val side = around.roundToPx()
                    val placed = measurable.measure(constraints.copy(minWidth = constraints.maxWidth + side * 2, maxWidth = constraints.maxWidth + side * 2))
                    layout(constraints.maxWidth, placed.height - over.roundToPx()) { placed.place(-side, 0) }
                }) {
                    Landscape(hour, true, Modifier.matchParentSize())
                    val ink = Light.at(hour).ink
                    // Next to the house, and with less of the hills when there is little height.
                    val beside = if (screen.screenWidthDp > 600) (screen.screenWidthDp * 0.48f).dp else 0.dp
                    Column(Modifier.statusBarsPadding().padding(top = 56.dp)) {
                        val greeting = if (hour < 5) "Still up" else if (hour < 12) "Good morning" else if (hour < 18) "Good afternoon" else "Good evening"
                        Text(if (current != null) "$greeting, ${state.user?.name?.substringBefore(' ')}" else "Your day", Modifier.padding(start = beside).padding(horizontal = 20.dp), ink, style = type.headlineMedium)
                        // Below it is for the hills, however large the text is.
                        Text(format(today, "EEEEdMMMM"), Modifier.padding(start = beside).padding(start = 20.dp, end = 20.dp, bottom = if (isLow) 34.dp else 124.dp), ink)
                    }
                }
            }
            if (current != null) item("card") {
                AnimatedContent(
                    current, Modifier.padding(horizontal = 18.dp), contentKey = { it.task.id },
                    transitionSpec = {
                        if (backwards) (slideInHorizontally { -it / 3 } + fadeIn()) togetherWith fadeOut()
                        else (slideInVertically { it / 12 } + scaleIn(initialScale = 0.96f) + fadeIn()) togetherWith (if (thrown) ExitTransition.None else slideOutHorizontally { -it / 3 } + fadeOut())
                    }, label = "card",
                ) { item ->
                    Swiped(item.task.id == current.task.id && !thrown, onThrow = { thrown = it }, onDone = { right ->
                        act(swiped = true) { planning.choose(item, jsonOf("due_date" to if (right) today else addDays(today, 1))) }
                    }) { PlanCard(item, "${progress.number} of ${progress.total}") { if (item.task.id == current.task.id) act { planning.complete(item) } } }
                }
                // For the next card.
                LaunchedEffect(current.task.id) { thrown = false }
            }
            if (current != null) item("choices") { Choices(current, planning) { act(run = it) } }
            if (current != null) item("quiet") {
                FlowRow(Modifier.fillMaxWidth().padding(horizontal = 8.dp), Arrangement.SpaceBetween) {
                    Button("Back", kind = Weight.Quiet, icon = Symbol.Left, enabled = progress.canGoBack) { act(true) { planning.goBack() } }
                    Button("Already done", kind = Weight.Quiet, icon = Symbol.Check) { act { planning.complete(current) } }
                    Button("That’s enough", kind = Weight.Quiet) { act { planning.finish() } }
                }
            }
            if (current == null) {
                groups(groups)
                if (day.isEmpty()) item("nothing") { Empty("Nothing planned", "A day off, or room for something new.") }
                item("add") { AddRow("Add task") { ui.addTask(Defaults(dueDate = today)) } }
                if (day.size > 1) item("tip") { Small("Hold a task to drag it into the order you want to do them. Those with a time follow the clock.", Modifier.padding(horizontal = 20.dp, vertical = 6.dp)) }
                item("end") {
                    // Below each other with large text.
                    FlowRow(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.SpaceBetween, Arrangement.spacedBy(6.dp)) {
                        if (progress.canGoBack) Button("Back", kind = Weight.Quiet, icon = Symbol.Left) { act(true) { planning.goBack() } }
                        else if (state.toPlan.isNotEmpty()) Button("Go through it again", kind = Weight.Quiet, icon = Symbol.Repeat) { act { planning.again() } }
                        // Keeps the other one at the end.
                        else Spacer(Modifier)
                        Button("Start my day", kind = Weight.Primary) {
                            planning.finish()
                            ui.tab("/today")
                        }
                    }
                }
            }
            val dots = minOf(24, maxOf(planned + done, pace?.count ?: 0))
            if (dots > 0) item("fullness") {
                Column(Modifier.fillMaxWidth().padding(20.dp, 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        repeat(dots) { i -> Dot(if (i < done) tones.accent.copy(0.4f) else if (i < done + planned) (if (pace != null && i >= pace.count) tones.soon else tones.accent) else tones.line, 9.dp) }
                    }
                    Small(fullness.text, color = if (fullness.over) tones.soon else tones.muted)
                }
            }
        }
        Column(if (isPast) Modifier.background(tones.background) else Modifier) {
            Box(Modifier.statusBarsPadding().padding(4.dp)) { IconButton(Symbol.Left, "Back", color = if (isPast) tones.text else Light.at(hour).ink) { ui.back() } }
            if (isPast) Line()
        }
    }
}

/** Makes what follows larger on all sides, without taking more space. */
private fun Modifier.outset(by: Dp) = layout { measurable, constraints ->
    val more = by.roundToPx() * 2
    val placeable = measurable.measure(constraints.offset(more, more))
    layout(placeable.width - more, placeable.height - more) { placeable.place(-more / 2, -more / 2) }
}

/** To the right is for today, and to the left for tomorrow. */
@Composable
private fun Swiped(enabled: Boolean, onThrow: (isGoing: Boolean) -> Unit, onDone: (right: Boolean) -> Unit, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val shift = remember { Animatable(0f) }
    var width by remember { mutableIntStateOf(1) }
    val reach = with(LocalDensity.current) { 84.dp.toPx() }
    val armed by remember(reach) { derivedStateOf { abs(shift.value) > reach } }
    LaunchedEffect(armed) { if (armed) haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) }
    Box(
        // What is half transparent is cut off at its edges, and the labels and the shadow are outside of the card.
        Modifier.onSizeChanged { width = it.width }.outset(16.dp).graphicsLayer {
            translationX = shift.value
            rotationZ = shift.value / width * 9
            alpha = (1.5f - abs(shift.value) / width).coerceIn(0f, 1f)
        }.padding(16.dp).draggable(
            rememberDraggableState { by -> scope.launch { shift.snapTo(shift.value + by) } }, Orientation.Horizontal, enabled,
            onDragStopped = {
                val x = shift.value
                scope.launch {
                    if (abs(x) > reach) {
                        onThrow(true)
                        // It counts, also when something gets in the way of the animation.
                        try { shift.animateTo(sign(x) * width * 1.5f, tween(180)) } catch (_: CancellationException) { ensureActive() }
                        onDone(x > 0)
                        // There is another card by now. If not, this one has to come back.
                        delay(600)
                        onThrow(false)
                    }
                    shift.animateTo(0f)
                }
            },
        ),
    ) {
        content()
        @Composable
        fun Mark(text: String, side: Alignment, direction: Int) = Text(
            text, Modifier.align(side).offset(y = (-9).dp).padding(horizontal = 14.dp).graphicsLayer { alpha = (shift.value * direction / reach).coerceIn(0f, 1f) }.clip(shapes.large)
                .background(if (armed) tones.accent else tones.hover).padding(14.dp, 5.dp), if (armed) tones.onAccent else tones.text, style = type.titleSmall,
        )
        // Said by the buttons below already.
        Box(Modifier.matchParentSize().clearAndSetSemantics {}) {
            Mark("Today", Alignment.TopStart, 1)
            Mark("Tomorrow", Alignment.TopEnd, -1)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlanCard(item: ToPlan, count: String, onComplete: () -> Unit) {
    val scope = rememberCoroutineScope()
    val complete by rememberUpdatedState(onComplete)
    /** Shown as done for a moment, before the next one comes. */
    var checked by remember { mutableStateOf(false) }
    val ui = ui
    val state = state
    val tones = tones
    val (task, reason) = item
    val today = state.today
    val why = when (reason) {
        Reason.Overdue -> "Was due ${formatDate(task.dueDate!!, today).replace("Yesterday", "yesterday")}"
        Reason.Today -> "Due today"
        Reason.Good -> describeRipeness(task, today)
        else -> if (task.dueDate != null) "Coming up ${formatDate(task.dueDate, today).replace("Tomorrow", "tomorrow")}" else "Important, without a date"
    }
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).shadow(3.dp, shapes.large).clip(shapes.large).background(tones.raised).border(1.dp, tones.line, shapes.large).clickable(onClickLabel = "Open task") { ui.openTask(task.id) }.padding(18.dp), Arrangement.spacedBy(9.dp)) {
        Row {
            Text(why, Modifier.weight(1f), if (reason == Reason.Overdue) tones.overdue else tones.accent, style = type.labelMedium)
            // Says which one it is now, as someone would choose for a task they never heard of.
            Small(count, Modifier.semantics { contentDescription = "$count: ${task.name}"; liveRegion = LiveRegionMode.Polite })
        }
        Row {
            // Next to the middle of the first line, whatever the size of the text.
            val middle = with(LocalDensity.current) { (type.headlineSmall.fontSize * 0.355f).roundToPx() }
            Check(task, checked, Modifier.alignBy { it.measuredHeight / 2 + middle }.layout { check, limits ->
                // Takes as little room as the circle does. What can be tapped is larger.
                val placed = check.measure(limits)
                val circle = 20.dp.roundToPx()
                layout(circle + 8.dp.roundToPx(), circle) { placed.place((circle - placed.width) / 2, (circle - placed.height) / 2) }
            }, 20.dp) {
                if (!checked) scope.launch {
                    checked = true
                    delay(260)
                    complete()
                    // If there is no other card by now.
                    delay(600)
                    checked = false
                }
            }
            Text(task.name, Modifier.weight(1f).alignBy(FirstBaseline), if (checked) tones.muted else tones.text, style = type.headlineSmall, maxLines = 6, overflow = TextOverflow.Ellipsis, textDecoration = if (checked) TextDecoration.LineThrough else null)
        }
        val about = remember(task.description) { summaryOf(task.description) }
        if (about.isNotEmpty()) Text(about, color = tones.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
        @Composable
        fun Detail(icon: Symbol, text: String, color: androidx.compose.ui.graphics.Color = tones.muted) = Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, color, 15.dp)
            Text(text, color = if (icon == Symbol.Label) color else tones.muted, style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            val project = state.project(task.projectId)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Dot(colorNamed(project?.color), 9.dp)
                Small(project?.name.orEmpty())
            }
            state.task(task.parentId)?.let { Detail(Symbol.Subtasks, it.name) }
            if (task.priority < 4) Detail(Symbol.Flag, PRIORITY_NAMES[task.priority], tones.priority(task.priority))
            if (task.dueTime != null) Detail(Symbol.Clock, formatTime(task.dueTime))
            if (task.recurrence != null) Detail(Symbol.Repeat, describeRule(task.recurrence))
            val subtasks = state.subtasksOf(task.id)
            if (subtasks.isNotEmpty()) Detail(Symbol.Subtasks, "${subtasks.count { !it.isDone }} subtasks to do")
            for (label in task.labels) Detail(Symbol.Label, label, labelColor(label))
            val others = state.membersOf(task.projectId).filter { it.id != state.me }
            if (others.isNotEmpty()) Detail(Symbol.Users, "Also for ${if (others.size == 1) others[0].name else "${others.size} others"}")
        }
    }
}

@Composable
private fun Choices(item: ToPlan, planning: Planning, act: (() -> Unit) -> Unit) {
    val ui = ui
    val tones = tones
    val today = state.today
    val (task, reason) = item
    val skip = planning.skipTo(task)
    val tomorrow = addDays(today, 1)
    val choices = listOf(
        Choice("Today", if (reason.isSuggestion && reason != Reason.Good) "Get ahead" else "I’ll do it", Symbol.Today) { act { planning.choose(item, jsonOf("due_date" to today)) } },
        Choice("Tomorrow", format(tomorrow, "EEEE"), Symbol.Tomorrow) { act { planning.choose(item, jsonOf("due_date" to tomorrow)) } },
        // Another date is only applied once the picker closes, as it can take a few steps.
        Choice("Later", "Pick a day", Symbol.Calendar) { ui.pickDateOnce(task.schedule) { act { planning.choose(item, it) } } },
        if (reason.isSuggestion) Choice("Not now", "Leave it as it is", Symbol.Right) { act { planning.choose(item) } }
        else if (skip != null) Choice("Skip it", "Again ${formatDate(skip, today).replace("Tomorrow", "tomorrow")}", Symbol.Repeat) { act { planning.letGo(item) } }
        else Choice("Let it go", "Takes off the date", Symbol.Close) { act { planning.letGo(item) } },
    )
    Column(Modifier.padding(horizontal = 18.dp, vertical = 14.dp), Arrangement.spacedBy(9.dp)) {
        for (row in choices.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            for (choice in row) {
                val main = choice.name == "Today"
                val ink = if (main) tones.onAccent else tones.text
                Row(Modifier.weight(1f).clip(shapes.large).background(if (main) tones.accent else tones.hover).clickable(role = Role.Button, onClick = choice.run).padding(13.dp, 12.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                    Icon(choice.icon, if (main) ink else tones.accent, 24.dp)
                    Column {
                        Text(choice.name, color = ink, style = type.titleSmall)
                        Text(choice.hint, Modifier.alpha(0.85f), ink, style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/** Gives the date if it changed. */
private fun Ui.pickDateOnce(value: Schedule, done: (JsonObject) -> Unit) = pickDate(value, removable = false) { change ->
    val latest = change(value)
    if (latest != value) done(toJson(latest) as JsonObject)
}
