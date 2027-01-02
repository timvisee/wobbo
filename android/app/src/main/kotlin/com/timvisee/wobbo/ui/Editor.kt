// Adding tasks, and the name of a task in which details can be typed too.

package com.timvisee.wobbo.ui

import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.OutputTransformation
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.DontMemoize
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.State
import com.timvisee.wobbo.data.person
import com.timvisee.wobbo.data.sectionsOf
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement

/** What is typed, along with the pieces of it that shouldn't mean anything. */
@Stable
class Typed(text: String, ignored: List<Span> = emptyList()) {
    val field = TextFieldState(text)
    var ignored by mutableStateOf(ignored)
    val text get() = field.text.toString()
    val caret get() = field.selection.end

    /** The text that [ignored] is about. */
    private var known = text

    fun changed(next: String, caret: Int) {
        if (next == known) return
        ignored = moveIgnored(ignored, known, next, caret)
        known = next
    }

    fun edit(next: String, caret: Int) {
        field.edit { become(next, caret) }
        changed(next, caret)
    }

    fun set(text: String, ignored: List<Span> = emptyList()) {
        known = text
        field.setTextAndPlaceCursorAtEnd(text)
        this.ignored = ignored
    }

    /** Tapping a word that means something makes it plain text, and the other way around. */
    fun toggle(at: Int, parsed: Parsed): Boolean {
        val match = parsed.matches.find { at in it.start..it.end }
        val plain = ignored.find { !it.fixed && at in it.start..it.end }
        if (match != null) ignored = ignored.filter { it.start < match.start || it.end > match.end } + Span(match.start, match.end)
        else if (plain != null) ignored = ignored - plain
        else return false
        return true
    }
}

private val WORD = Regex("""(?:^|\s)([#@+/][^\s#@+/]*)$""")

private val WAIT = Regex("""(?:^|\s)(?:wait|hide)\s+(?:until|till)(\s+&?[^&]{0,80})?$""", RegexOption.IGNORE_CASE)
private val TASK = Regex("""(?:^|\s)(&(?:[^\s&][^&\n]{0,80})?)$""")

/** [insert] takes the place of what was typed of it. Without that, it asks for a day. */
private class Suggestion(val label: String, val insert: String?, /** The project, if it's another one. */ val place: String? = null)

/** Names of projects and such for the word at the cursor, and how much of the text that is. */
private fun suggestionsFor(typed: Typed, parsed: Parsed, state: State, projectId: String, subtask: Boolean, self: String?, parent: String?): Pair<Int, List<Suggestion>> {
    val before = typed.text.take(typed.caret)
    fun placeOf(task: Task) = if (task.projectId == projectId) null else state.project(task.projectId)?.name
    /** It means something already, or was there before. */
    fun settled(length: Int): Boolean {
        val start = before.length - length
        val end = before.trimEnd().length
        return (parsed.matches.map { Span(it.start, it.end) } + typed.ignored).any { it.end > start + 1 && it.start < end && it.end >= minOf(end, start + 2) }
    }
    val wait = if (state.uses(Feature.Waiting)) WAIT.find(before) else null
    if (wait != null) {
        val rest = wait.groupValues[1]
        if (settled(rest.length)) return 0 to emptyList()
        val query = rest.trim().removePrefix("&")
        val days = if ('&' in rest) emptyList() else listOf("Tomorrow", "Next week").filter { fold(query) in fold(it) }.map { Suggestion(it, " ${it.lowercase()} ") } + listOf(Suggestion("Pick a date…", null)).filter { query.isEmpty() }
        return rest.length to days + state.suggestWaits(query, projectId, self, parent).tasks.map { Suggestion("&${it.typedName}", " &${it.typedName} ", placeOf(it)) }
    }
    val task = TASK.find(before)?.groupValues?.get(1)
    if (task != null) return task.length to if (settled(task.length)) emptyList() else state.suggestTasks(task.drop(1), projectId, self).tasks.map { Suggestion("&${it.typedName}", "&${it.typedName} ", placeOf(it)) }
    val (word, names) = namesFor(before, state, projectId, subtask)
    return word.length to names.map { Suggestion("${word[0]}$it", "${word[0]}$it ") }
}

private fun namesFor(before: String, state: State, projectId: String, subtask: Boolean): Pair<String, List<String>> {
    val word = WORD.find(before)?.groupValues?.get(1) ?: return "" to emptyList()
    val names = when (word[0]) {
        '#' -> if (subtask) emptyList() else state.activeProjects.map { it.name }
        '@' -> state.labels
        '+' -> state.membersOf(projectId).map { it.name }
        else -> if (subtask) emptyList() else state.data.sectionsOf(projectId).map { it.name }
    }
    val query = fold(word.drop(1))
    return word to names.distinct().filter { query in fold(it) && !it.equals(word.drop(1), true) }.sortedByDescending { fold(it).startsWith(query) }.take(30)
}

private fun Tones.colorOf(match: Match, parsed: Parsed) = if (match.kind == Kind.Priority) priority(parsed.priority ?: 4) else accent

/** A rounded background behind a part of a text, on each line that it's on. */
fun DrawScope.highlight(text: TextLayoutResult, start: Int, end: Int, color: androidx.compose.ui.graphics.Color, radius: Float, aside: Float = 1.5.dp.toPx()) {
    for (line in text.getLineForOffset(start)..text.getLineForOffset(end - 1)) {
        val from = maxOf(start, text.getLineStart(line))
        val to = minOf(end, text.getLineEnd(line, true))
        if (from >= to) continue
        val left = text.getBoundingBox(from)
        val right = text.getBoundingBox(to - 1)
        val x = minOf(left.left, right.left) - aside
        drawRoundRect(color, Offset(x, text.getLineTop(line)), Size(maxOf(left.right, right.right) + aside - x, text.getLineBottom(line) - text.getLineTop(line)), CornerRadius(radius))
    }
}

@Composable
fun TaskText(typed: Typed, parsed: Parsed, modifier: Modifier = Modifier, hint: String = "", style: TextStyle = type.titleLarge, focus: FocusRequester = remember { FocusRequester() }, action: ImeAction = ImeAction.Done, onFocus: (Boolean) -> Unit = {}, onPaste: (String) -> Boolean = { false }, onSubmit: () -> Unit) {
    val tones = tones
    var layout by remember { mutableStateOf<() -> TextLayoutResult?>({ null }) }
    val latest by rememberUpdatedState(parsed)
    // References to the same function are equal, also when what it uses changed since.
    val submit = remember { arrayOf(onSubmit) }
    SideEffect { submit[0] = onSubmit }
    val scope = rememberCoroutineScope()
    // Undoing goes around the transformation of what is typed.
    LaunchedEffect(typed) { snapshotFlow { typed.text }.collect { typed.changed(it, typed.caret) } }
    val round = LocalStyle.current.round
    val paste by rememberUpdatedState(onPaste)
    val inks by rememberUpdatedState(tones)
    // Always the same ones, as others would interrupt the keyboard at every letter.
    val shown = remember {
        OutputTransformation { for (match in latest.matches) if (match.end <= length) addStyle(SpanStyle(lerp(inks.text, inks.colorOf(match, latest), 0.6f)), match.start, match.end) }
    }
    val change = remember(typed) {
        InputTransformation {
            val next = asCharSequence().toString()
            val added = next.length - originalText.length
            if ('\n' in next) {
                if (added > 1 && paste(next)) return@InputTransformation revertAllChanges()
                // Return on a keyboard, as a name has a single line. That changes the text, which has to wait for this.
                if (added == 1) {
                    revertAllChanges()
                    scope.launch { submit[0]() }
                    return@InputTransformation
                }
                become(next.replace('\n', ' '), selection.end)
            }
            typed.changed(asCharSequence().toString(), selection.end)
        }
    }
    BasicTextField(
        typed.field,
        modifier.focusRequester(focus).onFocusChanged { onFocus(it.isFocused) }.onPreviewKeyEvent { event ->
            val isReturn = event.key == Key.Enter || event.key == Key.NumPadEnter
            if (isReturn && event.type == KeyEventType.KeyDown) submit[0]()
            isReturn
        }.named("Task name", typed.field.text.isEmpty()).semantics {
            // The same as tapping a word.
            customActions = latest.matches.map { match -> CustomAccessibilityAction("Use “${match.text.trim()}” as text") { typed.toggle(match.start + 1, latest) } }
        }.pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown(false, PointerEventPass.Initial)
                val up = waitForUpOrCancellation(PointerEventPass.Initial) ?: return@awaitEachGesture
                if (up.uptimeMillis - down.uptimeMillis > 300) return@awaitEachGesture
                val text = layout() ?: return@awaitEachGesture
                val at = text.getOffsetForPosition(up.position)
                // Not when it's in the empty space behind it.
                if (typed.text.isEmpty()) return@awaitEachGesture
                val box = text.getBoundingBox(at.coerceAtMost(typed.text.length - 1))
                if (up.position.x <= box.right + 12) typed.toggle(at, latest)
            }
        },
        textStyle = style.copy(color = tones.text), cursorBrush = SolidColor(tones.accent), onTextLayout = { layout = it }, inputTransformation = change, outputTransformation = shown,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = action), onKeyboardAction = { submit[0]() }, decorator = { field ->
        Box {
            if (typed.text.isEmpty()) Text(hint, color = tones.muted, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // The text itself can only have square backgrounds.
            Box(Modifier.drawBehind {
                val text = layout() ?: return@drawBehind
                for (match in parsed.matches) if (match.end <= text.layoutInput.text.length) highlight(text, match.start, match.end, tones.colorOf(match, parsed).copy(0.17f), 4.dp.toPx() * round)
            }) { field() }
        }
    })
}

/** Names that can be picked instead of typing them. */
@Composable
fun Suggestions(typed: Typed, parsed: Parsed, projectId: String, subtask: Boolean, modifier: Modifier = Modifier, self: String? = null, parent: String? = null) {
    val ui = ui
    val state = state
    val (length, found) = remember(typed.text, typed.caret, parsed, state, projectId) { suggestionsFor(typed, parsed, state, projectId, subtask, self, parent) }
    if (found.isEmpty()) return
    fun insert(text: String, caret: Int = typed.caret) {
        val before = typed.text.take(caret - length) + text
        typed.edit(before + typed.text.drop(caret), before.length)
    }
    LazyRow(modifier, rememberLazyListState(), PaddingValues(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
        items(found) { each -> Pill(each.label, if (each.insert == null) Symbol.Calendar else null, place = each.place) {
            val caret = typed.caret
            if (each.insert != null) insert(each.insert) else ui.pickDay("Wait until", addDays(state.today, 1)) { insert(" $it ", caret) }
        } }
    }
}

@Composable
fun Pill(text: String, icon: Symbol? = null, chosen: Boolean = false, color: androidx.compose.ui.graphics.Color? = null, lead: (@Composable () -> Unit)? = null, about: String? = null, place: String? = null, onClick: () -> Unit) {
    val tones = tones
    Row(
        Modifier.heightIn(min = 36.dp).clip(CircleShape).background(if (chosen) tones.accentSoft else androidx.compose.ui.graphics.Color.Transparent).border(1.dp, if (chosen) tones.accentSoft else tones.line, CircleShape)
            .clickable(role = Role.Button, onClick = onClick).then(if (about != null) Modifier.semantics { contentDescription = "$about: $text" } else Modifier).padding(horizontal = 12.dp, vertical = 6.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        if (lead != null) lead() else if (icon != null) Icon(icon, color ?: if (chosen) tones.accent else tones.muted, 16.dp, color != null)
        Text(text, Modifier.widthIn(max = 210.dp), if (chosen) tones.text else tones.muted, style = type.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (place != null) Small(place, Modifier.widthIn(max = 90.dp), maxLines = 1)
    }
}

/** Without bullets, numbers and checkboxes. */
/** When a text from another app is a list. A title with a link isn't. */
fun linesIn(text: String): List<String> = pastedLines(text).takeIf { lines -> lines.size > 1 && lines.none { Regex("""https?://\S+""").matches(it) } }.orEmpty()
fun pastedLines(text: String): List<String> = text.split('\n').map { it.replace(Regex("""^\s*(?:(?:[-*•]|\d+[.)])\s+)?(?:\[[ x]?]\s+)?""", RegexOption.IGNORE_CASE), "").trim() }.filter { it.isNotEmpty() }
private const val MAX_PASTED = 500

/** Where to keep what was typed but not added yet, for the next time. */
private const val DRAFT = "draft"

/** A new task that isn't added yet, with what was chosen for it. */
@Serializable
private data class Draft(
    val text: String, val description: String, val ignored: List<Span> = emptyList(), val defaults: Defaults = Defaults(),
    val schedule: Schedule? = null, val priority: Int? = null, val place: Place? = null, val assigned: Assigned? = null, val turns: List<String> = emptyList(), val labels: List<String>? = null, val over: String? = null, val unlabeled: List<String> = emptyList(),
    /** A list that was pasted, as separate tasks. */
    val pasted: List<String> = emptyList(),
) {
    @Serializable data class Place(val projectId: String, val sectionId: String?)
    @Serializable data class Assigned(val id: String?)
}

/** With the day and places that still make sense. Nothing when that leaves nothing. */
private fun draftOf(text: String?, state: State, given: Defaults): Draft? {
    if (text.isNullOrBlank()) return null
    // Older versions only kept the text.
    val draft = runCatching { json.decodeFromString<Draft>(text) }.getOrElse { return Draft(text.substringBefore('\n'), text.substringAfter('\n', ""), defaults = given) }
    val exists = { projectId: String, sectionId: String? -> state.project(projectId) != null && (sectionId == null || state.data.sections.any { it.id == sectionId }) }
    val from = draft.defaults
    val gone = from.projectId != null && !exists(from.projectId, from.sectionId)
    return draft.copy(
        defaults = from.copy(projectId = from.projectId.takeIf { !gone }, sectionId = from.sectionId.takeIf { !gone }, dueDate = from.dueDate?.let { maxOf(it, state.today) }),
        place = draft.place?.takeIf { exists(it.projectId, it.sectionId) },
    )
}

fun Ui.addTask(defaults: Defaults = Defaults()) {
    var project by mutableStateOf(defaults.projectId)
    sheet(project = { project }) { close -> TaskEditor(defaults, { project = it }, close) }
    sheets.last().adds = true
}

/** What was chosen with the buttons. Null for what wasn't. */
private class Picked(val schedule: Schedule?, val priority: Int?, val assigned: Pair<String?, Unit>?, val turns: List<String>, val labels: List<String>?, val over: String?, /** Labels in the text that were taken off. */ val unlabeled: List<String>)

/** Everything about a new task as it is now. */
private class Entry(text: String, ignored: List<Span>, state: State, link: (Task) -> String, private val defaults: Defaults, base: Pair<String, String?>, picked: Picked) {
    private val subtask = defaults.parentId != null
    val parsed = parse(text, state.context(base.first, subtask, ignored = ignored, link = link))
    /** What was typed about the place. What is picked wins over that, until it's another one. */
    val typedPlace = "${parsed.projectId.orEmpty()}/${parsed.sectionId.orEmpty()}"
    private val over = picked.over != null && picked.over == typedPlace
    val projectId = if (over) base.first else parsed.projectId ?: base.first
    val sectionId = if (over) base.second else parsed.sectionId ?: base.second.takeIf { projectId == base.first }
    // Not today, as on that page, when it waits until later.
    val whenDue = picked.schedule ?: Schedule(parsed.dueDate ?: defaults.dueDate.takeIf { parsed.waitUntil == null && parsed.waitsFor == null }, parsed.dueTime, parsed.recurrence)
    val priority = picked.priority ?: parsed.priority ?: defaults.priority
    val assignee = (if (picked.assigned != null) picked.assigned.first else parsed.assigneeId ?: defaults.assigneeId)?.let { state.data.person(projectId, it) }
    val labels = ((picked.labels ?: defaults.labels) + (parsed.labels - picked.unlabeled.toSet())).distinct()
    val template = Task(id = "", projectId = projectId, content = parsed.content, assigneeId = assignee?.id, turns = picked.turns, recurrence = whenDue.recurrence)
    /** Only while it repeats, and everyone has access to the project. */
    private val takes = turnsOf(template, state.membersOf(projectId)).map { it.id }.takeIf { it.size == picked.turns.size }.orEmpty()
    val next = if (takes.isEmpty()) null else nextTurn(template, state.membersOf(projectId))

    val waitsFor = parsed.waitsFor?.takeIf { state.task(it) != null }

    fun input(description: String, name: String = parsed.content): JsonObject {
        val content = fitting(name)
        val long = content.length > 2000
        return jsonOf(
            "content" to if (long) "${content.take(1990)}…" else content, "description" to if (long) listOf(content, description).filter { it.isNotEmpty() }.joinToString("\n\n").take(20_000) else description, "priority" to priority, "labels" to labels, "wait_until" to parsed.waitUntil, "waits_for" to waitsFor, "assignee_id" to assignee?.id,
        ) + (json.encodeToJsonElement(whenDue) as JsonObject) + (if (takes.isNotEmpty()) jsonOf("turns" to takes) else JsonObject(emptyMap())) +
            (if (subtask) jsonOf("parent_id" to defaults.parentId) else jsonOf("project_id" to projectId, "section_id" to sectionId))
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun TaskEditor(given: Defaults, onPlace: (String) -> Unit, close: () -> Unit) {
    val ui = ui
    val state = state
    val tones = tones
    val subtask = given.parentId != null
    val draft = if (subtask) "$DRAFT ${given.parentId}" else DRAFT
    /** Something else than what was shared from another app, for example. */
    val continues = given.text.isEmpty() && given.description.isEmpty()
    val saved = remember { if (continues) draftOf(ui.prefs.getString(draft, null), state, given) else null }
    /** Of the page where it was started, unless someone pointed at the place for it. */
    var defaults by remember { mutableStateOf(saved?.defaults?.copy(parentId = given.parentId)?.takeIf { given.before == null } ?: given) }
    /** From another app, which can be a whole list. */
    val lines = remember { linesIn(given.text) }
    val typed = remember { Typed(saved?.let { if (it.pasted.isEmpty()) it.text else "" } ?: if (lines.isEmpty()) given.text.replace(Regex("\\s+"), " ") else "", saved?.ignored.orEmpty()) }
    var description by remember { mutableStateOf(saved?.description ?: given.description) }
    var describing by remember { mutableStateOf(description.isNotEmpty()) }
    var pasted by remember { mutableStateOf(saved?.pasted ?: lines.take(MAX_PASTED)) }
    /** Lines that were too many. */
    var left by remember { mutableIntStateOf((lines.size - pasted.size).coerceAtLeast(0)) }

    // Choices made with the buttons, which win over what was typed.
    var schedule by remember { mutableStateOf(saved?.schedule) }
    var pickedPriority by remember { mutableStateOf(saved?.priority) }
    var place by remember { mutableStateOf(saved?.place?.takeIf { given.before == null }?.let { it.projectId to it.sectionId }) }
    var assigned by remember { mutableStateOf(saved?.assigned?.let { it.id to Unit }) }
    var turns by remember { mutableStateOf(saved?.turns.orEmpty()) }
    var pickedLabels by remember { mutableStateOf(saved?.labels) }
    var over by remember { mutableStateOf(saved?.over) }
    var unlabeled by remember { mutableStateOf(saved?.unlabeled.orEmpty()) }

    val base = place ?: ((defaults.projectId ?: state.data.projects.find { it.isInbox }?.id.orEmpty()) to defaults.sectionId)

    val picked = Picked(schedule, pickedPriority, assigned, turns, pickedLabels, over, unlabeled)
    fun entry(text: String, ignored: List<Span>) = Entry(text, ignored, state, { linkTo(ui.space.account.server, it) }, defaults, base, picked)
    val now = entry(typed.text, typed.ignored)
    val parsed = now.parsed
    LaunchedEffect(now.projectId) { onPlace(now.projectId) }

    val focus = remember { FocusRequester() }
    val descriptionFocus = remember { FocusRequester() }
    /** Whether someone asked for the description, instead of it being there already. */
    var asked by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(80)
        runCatching { focus.requestFocus() }
    }
    // Go on typing after choosing something, which is on top of this.
    val typing = WindowInsets.isImeVisible
    val onTop = ui.sheets.lastOrNull()?.adds == true
    val keyboard = LocalSoftwareKeyboardController.current
    val wasTyping = remember { booleanArrayOf(false) }
    if (onTop && typing) wasTyping[0] = true
    LaunchedEffect(onTop) {
        if (!onTop || !wasTyping[0]) return@LaunchedEffect
        delay(150)
        keyboard?.show()
    }
    /** Whether what is kept is from here. */
    val kept = remember { booleanArrayOf(false) }
    fun keep() {
        val left = if (pasted.isEmpty() && typed.text.isBlank() && description.isBlank()) "" else json.encodeToString(
            Draft(if (pasted.isEmpty()) typed.text else pasted.joinToString(" "), description, typed.ignored, defaults.copy(text = "", description = ""), schedule, pickedPriority, place?.let { Draft.Place(it.first, it.second) }, assigned?.let { Draft.Assigned(it.first) }, turns, pickedLabels, over, unlabeled, pasted),
        )
        // Not over what was left before, which this isn't about.
        if (!continues && !kept[0] && (left.isEmpty() || !ui.prefs.getString(draft, null).isNullOrBlank())) return
        kept[0] = !continues
        ui.prefs.edit().apply { if (left.isEmpty()) remove(draft) else putString(draft, left) }.apply()
    }
    // Android can end the app in the background, without telling.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { keep() }
    DisposableEffect(Unit) { onDispose { keep() } }

    fun reset() {
        // Stay open for the next one.
        typed.set("")
        description = ""
        // Or the keyboard goes away along with that.
        if (describing) runCatching { focus.requestFocus() }
        describing = false
        asked = false
        pasted = emptyList()
        schedule = null
        pickedPriority = null
        assigned = null
        turns = emptyList()
        pickedLabels = null
        over = null
        unlabeled = emptyList()
        // What was left belongs to another page.
        if (defaults != given) {
            defaults = given
            place = null
        }
    }
    fun submit() {
        if (pasted.isNotEmpty()) {
            // A line that is only a date still is a task.
            val inputs = pasted.map { line -> entry(line, emptyList()).let { it.input(description.trim(), it.parsed.content.ifEmpty { line }) } }
            val ids = ui.actions.addTasks(inputs)
            given.before?.let { before -> ui.actions.placeBefore(ids, before) }
            ui.markFresh(ids)
            val target = entry(pasted[0], emptyList()).projectId
            val where = if (target == given.projectId) "" else " to ${state.project(target)?.name}"
            ui.tell("${inputs.size} tasks added$where", "Undo") { ui.actions.takeBack(ids) }
            return reset()
        }
        // The last letters may not be on screen yet.
        val now = entry(typed.text, typed.ignored)
        val parsed = now.parsed
        if (parsed.content.isEmpty()) {
            if (typed.text.isBlank()) close()
            return
        }
        val id = ui.actions.addTask(now.input(description.trim()))
        given.before?.let { ui.actions.placeBefore(listOf(id), it) }
        ui.markFresh(listOf(id))
        if (!subtask) {
            // Say where it went when that isn't obvious.
            val where = if (now.projectId == given.projectId) "Task added" else "Added to ${state.project(now.projectId)?.name}"
            val until = formatWait(parsed.waitUntil, now.waitsFor, state.today) { state.task(it)?.content }
            ui.tell(if (until.isNotEmpty()) "$where, hidden $until" else where, "Open") { close(); ui.openTask(id) }
        }
        reset()
    }

    // A new one each time, as the field would keep the first one with the choices of that moment.
    val send: () -> Unit = @DontMemoize { submit() }
    Column(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(6.dp)) {
            if (pasted.isNotEmpty()) {
                Text("These are ${pasted.size} separate tasks", style = type.titleMedium)
                if (left > 0) Small("The other $left don’t fit, so paste those after this.")
                for (line in pasted.take(4)) Text("•  $line", color = tones.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (pasted.size > 4) Small("and ${pasted.size - 4} more")
                TextLink("Keep as one") {
                    typed.set((listOfNotNull(defaults.title) + pasted).joinToString(" "))
                    pasted = emptyList()
                }
            } else TaskText(
                typed, parsed, Modifier.fillMaxWidth(), if (subtask) "Subtask" else "Water plants every Sunday #home p2", focus = focus, action = ImeAction.Send,
                onPaste = { text ->
                    val lines = pastedLines(text)
                    if (typed.text.isBlank() && lines.size > 1) {
                        pasted = lines.take(MAX_PASTED)
                        left = lines.size - pasted.size
                        true
                    } else false
                },
                onSubmit = send,
            )
            if (describing) {
                MultilineField(description, { description = it }, "Description", Modifier.fillMaxWidth(), descriptionFocus, mentions = Mentions(now.projectId))
                LaunchedEffect(Unit) { if (asked) descriptionFocus.requestFocus() }
            }
        }
        Suggestions(typed, parsed, now.projectId, subtask, parent = given.parentId)
        val placeButton = @Composable { modifier: Modifier ->
            if (!subtask) Row(
                modifier.clip(CircleShape).clickable(role = Role.Button) { ui.pickProject(now.projectId, now.sectionId, "Add to") { project, section -> over = now.typedPlace.takeIf { it != "/" }; place = project to section } }.heightIn(min = 44.dp).padding(horizontal = 9.dp),
                Arrangement.spacedBy(7.dp), Alignment.CenterVertically,
            ) {
                val project = state.project(now.projectId)
                val section = state.data.sections.find { it.id == now.sectionId }
                ProjectMark(project)
                Text((project?.name ?: "") + (section?.let { " / ${it.name}" } ?: ""), Modifier.weight(1f, false), style = type.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Icon(Symbol.Down, tones.muted, 13.dp)
            }
        }
        val addButton = @Composable {
            val ready = pasted.isNotEmpty() || parsed.content.isNotEmpty()
            Button(if (pasted.isNotEmpty()) "Add ${pasted.size} tasks" else "Add", Modifier, Weight.Primary, Symbol.Plus, ready, onClick = send)
        }
        // On its side, a phone has no room for another row above the keyboard.
        val low = LocalConfiguration.current.screenHeightDp < 480
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = if (low) 4.dp else 10.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
                if (low) placeButton(Modifier.widthIn(max = 200.dp))
                val due = now.whenDue
                Pill(formatSchedule(due, state.today).ifEmpty { "Date" }, if (due.recurrence != null) Symbol.Repeat else Symbol.Calendar, due.dueDate != null, about = "Date") { ui.pickDate(due) { change -> schedule = change(schedule ?: due) } }
                Pill(if (now.priority < 4) PRIORITY_NAMES[now.priority] else "Priority", Symbol.Flag, now.priority < 4, tones.priority(now.priority).takeIf { now.priority < 4 }, about = "Priority") { ui.pickPriority(now.priority) { pickedPriority = it } }
                Pill(now.labels.joinToString().ifEmpty { "Labels" }, Symbol.Label, now.labels.isNotEmpty(), about = "Labels") { ui.pickLabels(now.labels) { pickedLabels = it; unlabeled = parsed.labels - it.toSet() } }
                if (state.isShared(now.projectId)) {
                    val person = now.assignee
                    Pill(person?.let { it.name + (now.next?.let { next -> ", then ${next.name}" } ?: "") } ?: "Assign", Symbol.User, person != null, lead = person?.let { { Avatar(it.id, it.name, 19.dp) } }, about = "Assignee") {
                        ui.pickTurns(now.template, { assigned = it to Unit }, { ids, repeat ->
                            turns = ids
                            if (ids.isNotEmpty() && now.assignee?.id !in ids) assigned = ids[0] to Unit
                            if (repeat != null) schedule = repeating(due, repeat, state.today)
                        })
                    }
                }
                if (!describing) Pill("Description", Symbol.List) { asked = true; describing = true }
            }
            if (low) Box(Modifier.padding(end = 14.dp)) { addButton() }
        }
        if (!low) {
            Line()
            Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 14.dp, top = 8.dp, bottom = 8.dp), if (subtask) Arrangement.End else Arrangement.SpaceBetween, Alignment.CenterVertically) {
                placeButton(Modifier.weight(1f, false))
                addButton()
            }
        }
    }
}

/** For suggesting other tasks after `&`. */
data class Mentions(val projectId: String, val self: String? = null)

/** Text of several lines, which continues lists. Say so when its height is limited. */
@Composable
fun MultilineField(value: String, onChange: (String) -> Unit, hint: String, modifier: Modifier = Modifier, focus: FocusRequester? = null, onFocus: (Boolean) -> Unit = {}, style: TextStyle = type.bodyMedium, mentions: Mentions? = null, isLimited: Boolean = false) = Column(modifier) {
    val tones = tones
    // A new field tells that it has no focus yet, which doesn't mean that someone left it.
    var had by remember { mutableStateOf(false) }
    val field = rememberFieldText(value, onChange)
    val change = remember {
        InputTransformation {
            val next = asCharSequence().toString()
            val caret = selection.end
            if (next.length > 20_000) become(next.take(20_000))
            // Pressed return.
            else if (next.length == originalText.length + 1 && caret > 0 && next[caret - 1] == '\n') continueList(next.take(caret - 1))?.let { (remove, add) ->
                val before = if (add.isEmpty()) next.take(caret - 1).dropLast(remove) else next.take(caret - 1) + add
                become(before + next.drop(caret), before.length)
            }
            field.typed(asCharSequence().toString())
        }
    }
    BasicTextField(
        field.state,
        // Leaves room for what is suggested. Without a limit to its height there would be nothing to share.
        (if (isLimited) Modifier.weight(1f, false) else Modifier).fillMaxWidth().then(if (focus != null) Modifier.focusRequester(focus) else Modifier).onFocusChanged { if (it.isFocused || had) onFocus(it.isFocused); had = it.isFocused }.named(hint, field.state.text.isEmpty()),
        textStyle = style.copy(color = tones.text, fontWeight = FontWeight.Normal), cursorBrush = SolidColor(tones.accent), keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
        inputTransformation = change,
        decorator = { inner ->
            Box {
                if (field.state.text.isEmpty()) Text(hint, color = tones.muted, style = style)
                inner()
            }
        },
    )
    if (mentions != null && had) {
        val ui = ui
        val state = state
        val caret = field.state.selection.end
        val typed = TASK.find(field.state.text.take(caret))?.groupValues?.get(1)
        val found = remember(typed, state, mentions) { typed?.let { state.suggestTasks(it.drop(1), mentions.projectId, mentions.self).tasks }.orEmpty() }
        if (typed != null && found.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 4.dp), Arrangement.spacedBy(7.dp)) {
            for (task in found) Pill("&${task.name}") {
                field.state.edit {
                    val link = "${linkTo(ui.space.account.server, task)} "
                    replace(caret - typed.length, caret, link)
                    placeCursorBeforeCharAt(caret - typed.length + link.length)
                }
                field.typed(field.state.text.toString())
            }
        }
    }
}
