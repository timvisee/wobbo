// Sheets to pick something for tasks.

package com.timvisee.wobbo.ui

import androidx.compose.ui.unit.Density
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.core.*
import kotlinx.coroutines.launch

/** Space inside of a sheet. */
val sheetPadding = PaddingValues(horizontal = 20.dp)

@Composable
fun Sep() = Line(Modifier.padding(vertical = 6.dp))

/**
 * [onChange] gets what to do to a schedule. This may be used for several tasks, which keep what isn't picked.
 * It's called once in the end, as it can take a few steps, which should be undone at once.
 */
fun Ui.pickDate(value: Schedule, removable: Boolean = value.dueDate != null, title: String = "Date", note: String? = null, onChange: (change: (Schedule) -> Schedule) -> Unit) {
    val changes = mutableListOf<(Schedule) -> Schedule>()
    fun apply() {
        if (changes.isEmpty()) return
        val all = changes.toList()
        changes.clear()
        onChange { all.fold(it) { current, change -> change(current) } }
    }
    sheet(title) { close ->
        var current by remember { mutableStateOf(value) }
        DatePicker(current, removable, note, { apply(); close() }) { change ->
            current = change(current)
            changes += change
        }
    }
    onSheetClosed(::apply)
}

/** On another day. An end before that is over, or it would be done after once. */
private fun Schedule.from(date: String) = copy(dueDate = date, recurrence = recurrence?.let { rule -> if ((endOf(rule) ?: date) < date) withEnd(rule, null) else rule })

@Composable
private fun DatePicker(value: Schedule, removable: Boolean, note: String?, close: () -> Unit, onChange: ((Schedule) -> Schedule) -> Unit) {
    val state = state
    val today = state.today
    val tones = tones
    var text by remember { mutableStateOf("") }
    val typed = remember(text, today) { parseDate(text, Context(today, localTime(), flexible = isFlexible(value.recurrence) || state.uses(Feature.Chores))) }
    fun pick(date: String?) {
        onChange { if (date != null) it.from(date) else Schedule() }
        close()
    }
    Column(Modifier.padding(sheetPadding).padding(bottom = 12.dp), Arrangement.spacedBy(8.dp)) {
        if (note != null) Small(note)
        Field(text, { text = it }, hint = "Type a date, “every Friday 9:00”", sentences = false) {
            if (typed.dueDate != null) onChange { reschedule(it, typed, today) }
            if (typed.dueDate != null || text.isEmpty()) close()
        }
        if (text.isNotEmpty()) {
            if (typed.dueDate != null) {
                val preview = reschedule(value, typed, today)
                val words = listOfNotNull(formatDate(preview.dueDate ?: typed.dueDate, today), preview.dueTime?.let { formatTime(it) }, preview.recurrence?.let { "· ${describeRule(it)}" }).joinToString(" ")
                Button(words, Modifier.fillMaxWidth(), Weight.Primary, Symbol.Check) {
                    onChange { reschedule(it, typed, today) }
                    close()
                }
            } else Small("Try “tomorrow 17:00” or “every 2 weeks”")
        } else Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), Arrangement.spacedBy(6.dp)) {
            for ((name, date, icon) in quickDates(today)) QuickDate(name, format(date, "EEEd"), icon, value.dueDate == date, Modifier.weight(1f).fillMaxHeight()) { pick(date) }
            if (removable) QuickDate("No date", "", Symbol.Close, false, Modifier.weight(1f).fillMaxHeight()) { pick(null) }
        }
        Days(value.dueDate, onPick = ::pick)
        Line()
        TimeRow(value.dueTime) { time -> onChange { it.copy(dueDate = it.dueDate ?: today, dueTime = time) } }
        Select("Repeat", listOf<Pair<String?, String>>(null to "Never") + repeatsFor(value, today), value.recurrence?.let { withEnd(it, null) }) { rule ->
            // Until the same day as before.
            onChange { it.copy(dueDate = it.dueDate ?: today, recurrence = if (rule == null || endOf(rule) != null) rule else withEnd(rule, it.recurrence?.let(::endOf))) }
        }
        val rule = value.recurrence
        if (rule != null) UntilRow(endOf(rule), value.dueDate ?: today) { end -> onChange { current -> current.copy(recurrence = current.recurrence?.let { withEnd(it, end) }) } }
        val flexible = isFlexible(rule)
        if (rule != null && flexibleRule(rule) != null && (flexible || state.uses(Feature.Chores))) {
            Toggle("Roughly", if (flexible) "Shows up in Today when it’s about time, and is never overdue. Doing it starts over from that day." else null, flexible) { on ->
                onChange { current -> current.copy(recurrence = current.recurrence?.let { (if (on) flexibleRule(it) else strictRule(it)) ?: it }) }
            }
        }
    }
}

/** The last day of something that repeats. */
@Composable
private fun UntilRow(value: String?, earliest: String, onPick: (String?) -> Unit) {
    val ui = ui
    val today = state.today
    Row(Modifier.fillMaxWidth().clip(shapes.small).clickable(role = Role.Button) {
        ui.sheet("Repeat until") { close -> Days(value, Modifier.padding(sheetPadding).padding(bottom = 12.dp), earliest) { close(); onPick(it) } }
    }.heightIn(min = 48.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text("Until", Modifier.weight(1f), style = type.bodyLarge)
        Text(value?.let { formatDate(it, today) } ?: "Forever", color = if (value != null) tones.accent else tones.muted, style = type.labelMedium)
        if (value != null) IconButton(Symbol.Close, "Without an end", size = 17.dp) { onPick(null) }
    }
}

private fun quickDates(today: String): List<Triple<String, String, Symbol>> = listOf(
    Triple("Today", today, Symbol.Today), Triple("Tomorrow", addDays(today, 1), Symbol.Tomorrow), Triple("Weekend", weekend(today), Symbol.Weekend), Triple("Next week", nextWeek(today), Symbol.Week),
).distinctBy { it.second }

/** The next Saturday. */
fun weekend(today: String) = addDays(today, 7 - (weekday(today) + 2) % 7)
fun nextWeek(today: String) = addDays(today, 7 - weekday(today))

@Composable
fun QuickDate(name: String, about: String, icon: Symbol, chosen: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val tones = tones
    Column(
        modifier.clip(shapes.medium).background(if (chosen) tones.accentSoft else tones.hover).selectable(chosen, role = Role.Button, onClick = onClick).padding(horizontal = 3.dp, vertical = 9.dp),
        Arrangement.spacedBy(3.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
    ) {
        Icon(icon, tones.accent, 21.dp)
        // There are four next to each other, so the largest text wouldn't fit.
        val density = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.05f))) {
            Text(name, style = type.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (about.isNotEmpty()) Text(about, color = tones.muted, style = type.labelSmall, maxLines = 1)
        }
    }
}

private fun repeatsFor(value: Schedule, today: String): List<Pair<String?, String>> {
    val date = value.dueDate ?: today
    val day = dayOf(date)
    val nth = if (day + 7 > daysInMonth(date)) -1 else (day + 6) / 7
    val (code, name) = DAY_CODES[weekday(date)] to DAY_NAMES[weekday(date)]
    val options = listOf(
        "FREQ=DAILY" to "Every day", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR" to "Every weekday", "FREQ=WEEKLY;BYDAY=$code" to "Every $name", "FREQ=MONTHLY;BYMONTHDAY=$day" to "Every month on the ${ordinal(day)}",
        "FREQ=MONTHLY;BYDAY=$nth$code" to "Every ${NTH_NAMES[nth]} $name of the month", "FREQ=YEARLY" to "Every year on ${format(date, "dMMMM")}",
    )
    // When it ends is below it.
    val rule = value.recurrence?.let { withEnd(it, null) }
    return if (rule == null || options.any { it.first == rule }) options else listOf(rule to describeRule(rule).replaceFirstChar { it.uppercase() }) + options
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TimeRow(value: String?, title: String = "Time", removable: Boolean = true, onPick: (String?) -> Unit) {
    var choosing by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().clip(shapes.small).clickable(role = Role.Button) { choosing = true }.heightIn(min = 48.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = type.bodyLarge)
        Text(value?.let { formatTime(it) } ?: "Add time", color = if (value != null) tones.accent else tones.muted, style = type.labelMedium)
        if (value != null && removable) IconButton(Symbol.Close, "Without a time", size = 17.dp) { onPick(null) }
    }
    if (choosing) {
        val (hour, minute) = (value ?: "09:00").split(':').map { it.toInt() }
        val picker = rememberTimePickerState(hour, minute, !(Formatting.hour12 ?: Formatting.device12))
        AlertDialog(
            { choosing = false }, { TextLink("Set") { choosing = false; onPick("%02d:%02d".format(java.util.Locale.ROOT, picker.hour, picker.minute)) } },
            dismissButton = { TextLink("Cancel", color = tones.muted) { choosing = false } }, text = { TimePicker(picker) }, containerColor = tones.raised,
        )
    }
}

private const val MONTHS = 1200

/** A calendar, a month at a time. */
@Composable
fun Days(value: String?, modifier: Modifier = Modifier, earliest: String? = null, onPick: (String) -> Unit) {
    val state = state
    val today = state.today
    val tones = tones
    val scope = rememberCoroutineScope()
    val start = monthStart(today)
    val first = remember { monthStart(value ?: today).let { (it.take(4).toInt() - start.take(4).toInt()) * 12 + it.substring(5, 7).toInt() - start.substring(5, 7).toInt() } }
    val pager = rememberPagerState(MONTHS / 2 + first) { MONTHS }
    val counts = remember(state) { state.available.filter { it.dueDate != null && !isForOther(it, state.me) }.groupingBy { it.dueDate!! }.eachCount() }
    val weekStart = state.settings.weekStart
    Column(modifier) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(format(addMonths(start, pager.currentPage - MONTHS / 2), "MMMMy"), Modifier.weight(1f), style = type.titleSmall)
            IconButton(Symbol.Left, "Previous month") { scope.launch { pager.animateScrollToPage(pager.currentPage - 1) } }
            IconButton(Symbol.Right, "Next month") { scope.launch { pager.animateScrollToPage(pager.currentPage + 1) } }
        }
        Row(Modifier.fillMaxWidth()) {
            for (i in 0 until 7) Text(format(addDays("2024-01-01", (i + weekStart) % 7), "EEEEE"), Modifier.weight(1f), tones.muted, style = type.labelSmall, textAlign = TextAlign.Center)
        }
        HorizontalPager(pager, beyondViewportPageCount = 1) { page ->
            val month = addMonths(start, page - MONTHS / 2)
            val before = (weekday(month) - weekStart + 7) % 7
            Column {
                for (week in 0 until 6) Row(Modifier.fillMaxWidth().height(40.dp)) {
                    for (i in 0 until 7) {
                        val date = addDays(month, week * 7 + i - before)
                        if (date.take(7) != month.take(7)) {
                            Spacer(Modifier.weight(1f))
                            continue
                        }
                        val chosen = date == value
                        val enabled = earliest == null || date >= earliest
                        Box(
                            Modifier.weight(1f).fillMaxHeight().padding(1.dp).clip(CircleShape).background(if (chosen) tones.accent else Color.Transparent)
                                .selectable(chosen, enabled, Role.Button) { onPick(date) }.semantics { contentDescription = format(date, "EEEEdMMMMy") },
                            Alignment.Center,
                        ) {
                            val color = if (chosen) tones.onAccent else if (date == today) tones.accent else if (date < today || !enabled) tones.muted else tones.text
                            Text("${dayOf(date)}", color = color, style = type.bodyMedium, fontWeight = if (date == today || chosen) FontWeight.Bold else null)
                            // How busy it is already.
                            Row(Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp), Arrangement.spacedBy(2.dp)) {
                                repeat(dotsFor(counts[date] ?: 0)) { Dot(if (chosen) tones.onAccent else tones.muted, 3.dp) }
                            }
                        }
                    }
                }
            }
        }
    }
}

fun dotsFor(amount: Int) = if (amount > 5) 3 else if (amount > 2) 2 else amount.coerceAtMost(1)

fun Ui.pickPriority(value: Int, onPick: (Int) -> Unit) = sheet("Priority") { close ->
    for (level in 1..4) Item(PRIORITY_NAMES[level], Symbol.Flag, color = tones.priority(level), fill = level < 4, chosen = level == value) { close(); onPick(level) }
}

/** Pick a project and optionally one of its sections. */
fun Ui.pickProject(projectId: String?, sectionId: String?, title: String = "Move to", onPick: (String, String?) -> Unit) = sheet(title) { close ->
    val state = state
    var filter by remember { mutableStateOf("") }
    // Mostly to move to another section, so where it is now comes first.
    val options = remember(state) {
        state.activeProjects.sortedByDescending { it.id == projectId }.flatMap { project -> listOf(project to null) + state.data.sections.filter { it.projectId == project.id }.sortedBy { it.position }.map { project to it } }
    }
    val words = wordsOf(filter)
    val wanted = fold(filter.trim())
    // The one with just that name is most likely.
    val found = options.filter { (project, section) -> fold("${project.name} ${section?.name.orEmpty()}").let { name -> words.all { it in name } } }.sortedByDescending { (project, section) -> words.isNotEmpty() && fold(section?.name ?: project.name) == wanted }
    if (options.size > 8) Field(filter, { filter = it }, Modifier.padding(sheetPadding).padding(bottom = 6.dp), hint = "Find a project", icon = Symbol.Search) {
        // Such as to hide the keyboard.
        if (words.isNotEmpty()) found.firstOrNull()?.let { (project, section) -> close(); onPick(project.id, section?.id) }
    }
    for ((project, section) in found) {
        val chosen = project.id == projectId && section?.id == sectionId
        Item(section?.name ?: project.name, modifier = if (section != null) Modifier.padding(start = 26.dp) else Modifier, chosen = chosen, lead = { if (section != null) Text("/", color = tones.muted) else ProjectMark(project) }) {
            close()
            onPick(project.id, section?.id)
        }
    }
    if (found.isEmpty()) Small("Nothing found", Modifier.padding(20.dp))
}

fun Ui.pickLabels(value: List<String>, onChange: (List<String>) -> Unit) = sheet("Labels") { _ ->
    val state = state
    var chosen by remember { mutableStateOf(value) }
    var text by remember { mutableStateOf("") }
    val typed = cleanLabel(text)
    val wanted = fold(typed)
    val options = remember(state, chosen, wanted) { (value + chosen + state.labels).distinct().filter { wanted in fold(it) } }
    val same = options.find { it.equals(typed, ignoreCase = true) } ?: options.find { fold(it) == wanted }
    fun toggle(label: String) {
        chosen = if (label in chosen) chosen - label else chosen + label
        onChange(chosen)
        text = ""
    }
    Field(text, { text = it }, Modifier.padding(sheetPadding).padding(bottom = 6.dp), hint = "Find or create a label", max = 60, sentences = false, icon = Symbol.Label) {
        if (typed.isNotEmpty()) toggle(same ?: options.firstOrNull { fold(it).startsWith(wanted) } ?: options.firstOrNull() ?: typed)
    }
    for (label in options) Item(label, Symbol.Label, color = labelColor(label), chosen = label in chosen) { toggle(label) }
    if (typed.isNotEmpty() && same == null) Item("Create @$typed", Symbol.Plus) { toggle(typed) }
    else if (options.isEmpty()) Small("Labels are for finding tasks of a kind, such as @errands.", Modifier.padding(20.dp))
}

/** Clear enough to read on the background. */
@Composable
fun labelColor(name: String): Color {
    val color = state.label(name)?.color ?: "gray"
    val background = tones.palette.background
    return remember(color, background) { readable(colorNamed(color).toHex(), background, 4.5).toColor() }
}

@Composable
fun PersonItems(projectId: String, value: String?, onPick: (String?) -> Unit) {
    val members = state.membersOf(projectId)
    var query by remember { mutableStateOf("") }
    if (members.size > MANY) Field(query, { query = it }, Modifier.padding(sheetPadding).padding(bottom = 6.dp), hint = "Find someone", icon = Symbol.Search)
    val found = findPeople(members, query)
    for (member in found) Item(member.name, chosen = member.id == value, lead = { Avatar(member.id, member.name) }) { onPick(member.id) }
    if (found.isEmpty()) Small("Nobody matches this", Modifier.padding(20.dp))
    if (value != null) Item("Unassign", Symbol.Close) { onPick(null) }
}

/** Assign several tasks. */
fun Ui.pickPerson(projectId: String, value: String?, onPick: (String?) -> Unit) = sheet("Assign to") { close -> PersonItems(projectId, value) { close(); onPick(it) } }

/** Assign a task, or let people take turns. That needs a task that repeats, so it's offered to make it do so. */
fun Ui.pickTurns(task: Task, onPick: (String?) -> Unit, onTurns: (List<String>, Repeat?) -> Unit, onSkip: (() -> Unit)? = null) = sheet("Assign to") { close ->
    val state = state
    val members = state.membersOf(task.projectId)
    val turns = turnsOf(task, members)
    val next = nextTurn(task, members)
    var chosen by remember { mutableStateOf<List<String>?>(null) }
    var repeat by remember { mutableStateOf(Repeat.Week) }
    fun setUp() {
        // In a small group most likely everyone, starting with who does it now.
        val everyone = members.map { it.id }.sortedByDescending { it == task.assigneeId }
        chosen = if (turns.isNotEmpty()) turns.map { it.id } else if (members.size > MANY) everyone.take(1) else everyone
    }
    val order = chosen
    if (order != null) {
        Small("Completing the task passes it on. Tap people in the order they take turns.", Modifier.padding(sheetPadding))
        for (member in members) {
            val place = order.indexOf(member.id) + 1
            Item(member.name, end = if (place > 0) "$place" else "", chosen = place > 0, lead = { Avatar(member.id, member.name) }) { chosen = if (place > 0) order - member.id else order + member.id }
        }
        Column(Modifier.padding(sheetPadding), Arrangement.spacedBy(8.dp)) {
            if (task.recurrence == null) Select("Repeat it", Repeat.entries.map { it to it.title }, repeat) { repeat = it }
            Button(if (order.size < 2) "Pick at least two" else "Take turns", Modifier.fillMaxWidth(), Weight.Primary, enabled = order.size > 1) {
                close()
                onTurns(order, if (task.recurrence == null) repeat else null)
            }
        }
        return@sheet
    }
    PersonItems(task.projectId, task.assigneeId) { close(); onPick(it) }
    if (turns.isEmpty() && !state.uses(Feature.Chores)) return@sheet
    Sep()
    if (turns.isNotEmpty() && next != null) {
        val current = members.find { it.id == task.assigneeId }
        if (onSkip != null && current != null && next.id != current.id) {
            Item(if (current.id == state.me) "Skip my turn" else "Skip ${current.name}’s turn", Symbol.Right, end = "then ${next.name}") { close(); onSkip() }
        }
        Item("Change turns…", Symbol.Edit) { setUp() }
        Item("Stop taking turns", Symbol.Close) { close(); onTurns(emptyList(), null) }
    } else Item("Take turns…", Symbol.Repeat) { setUp() }
}

/** Just a day, on or after another. */
fun Ui.pickDay(title: String, from: String, done: (String) -> Unit) = sheet(title) { close ->
    Days(null, Modifier.padding(sheetPadding).padding(bottom = 16.dp), from) { close(); done(it) }
}

/** Pick what tasks wait for: a day, another task in the project, or both. */
fun Ui.pickWait(tasks: List<Task>, done: () -> Unit = {}) = sheet(if (tasks.size > 1) "Hide ${tasks.size} tasks until" else "Hide this task until") { close ->
    val state = state
    val today = state.today
    val single = tasks.singleOrNull()?.let { state.task(it.id) ?: it }
    var text by remember { mutableStateOf("") }
    var calendar by remember { mutableStateOf(false) }
    val typed = remember(text) { parse(text, Context(today)) }
    val other = single?.let(state::blockerOf)
    val elsewhere = single != null && state.waitsElsewhere(single)
    val until = single?.waitUntil?.takeIf { it > today }
    val query = text.trim()
    val dates = if (typed.dueDate != null && typed.dueDate > today && typed.content.isEmpty()) listOf(Triple(formatDate(typed.dueDate, today), typed.dueDate, Symbol.Calendar))
    else listOf(
        Triple("Tomorrow", addDays(today, 1), Symbol.Tomorrow), Triple("Weekend", weekend(today), Symbol.Weekend), Triple("Next week", nextWeek(today), Symbol.Week), Triple("Next month", addMonths(monthStart(today), 1), Symbol.Calendar),
    ).filter { it.first.contains(query, ignoreCase = true) }.distinctBy { it.second }.sortedBy { it.second }
    val found = remember(state, query) { single?.let { state.suggestWaits(query, it.projectId, it.id) } }
    val others = found?.tasks.orEmpty().filter { it.id != single?.waitsFor }
    fun pick(vararg input: Pair<String, Any?>) {
        close()
        actions.wait(tasks.mapNotNull { state.task(it.id) }, jsonOf(*input))
        done()
    }
    if (until != null) Item(formatDate(until, today), Symbol.Wait, end = "Stop waiting") { pick("wait_until" to null) }
    if (other != null) Item("“${other.name}” is done", Symbol.Wait, end = "Stop waiting") { pick("waits_for" to null) }
    if (elsewhere) Item("A task in another project is done", Symbol.Wait, end = "Stop waiting") { pick("waits_for" to null) }
    if (until != null || other != null || elsewhere) Sep()
    Field(text, { text = it }, Modifier.padding(sheetPadding).padding(bottom = 6.dp), hint = if (single != null) "Type a date or find a task" else "Type a date", sentences = false) {
        if (query.isNotEmpty()) dates.firstOrNull()?.let { pick("wait_until" to it.second) } ?: others.firstOrNull()?.let { pick("waits_for" to it.id) }
    }
    for ((name, date, icon) in dates) Item(name, icon, end = format(date, "EEEdMMM")) { pick("wait_until" to date) }
    if (query.isEmpty()) {
        Item("Another day", Symbol.Calendar, chosen = false) { calendar = !calendar }
        if (calendar) Days(until, Modifier.padding(sheetPadding), addDays(today, 1)) { pick("wait_until" to it) }
    }
    if (others.isNotEmpty()) {
        if (dates.isNotEmpty()) Sep()
        Small("This other task is done", Modifier.padding(sheetPadding).padding(vertical = 4.dp))
        for (task in others) Item(task.name, Symbol.Done, end = if (task.projectId != single?.projectId) state.project(task.projectId)?.name else null) { pick("waits_for" to task.id) }
    }
    if (found != null && found.more > 0) Small("And ${found.more} more. Type to find them.", Modifier.padding(sheetPadding).padding(vertical = 8.dp))
    if (dates.isEmpty() && others.isEmpty()) Small("Nothing found. Try “friday” or “in 2 weeks”.", Modifier.padding(20.dp))
}

/** Pick one of the colors of projects and labels. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ColorPicker(value: String?, modifier: Modifier = Modifier, plain: Boolean = false, onPick: (String?) -> Unit) = FlowRow(modifier, Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
    val tones = tones
    for (name in (if (plain) listOf<String?>(null) else emptyList()) + COLORS.keys) {
        val color = name?.let(::colorNamed) ?: tones.raised
        Box(
            Modifier.size(38.dp).clip(CircleShape).background(color).then(if (name == null) Modifier.border(1.5.dp, tones.line, CircleShape) else Modifier)
                .selectable(name == value, role = Role.RadioButton) { onPick(name) }.semantics { contentDescription = name ?: "Plain" },
            Alignment.Center,
        ) { if (name == value) Icon(Symbol.Check, if (name == null) tones.text else Color.White, 19.dp) }
    }
}
