// Everything about a single task.

package com.timvisee.wobbo.ui

import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.Link
import com.timvisee.wobbo.data.State
import com.timvisee.wobbo.data.ancestorsOf
import com.timvisee.wobbo.data.person
import kotlinx.coroutines.delay
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement

@Composable
fun TaskPage(id: String) {
    val task = state.task(id)
    if (task != null) Tinted(task.projectId) { TaskContent(task) } else CompletedTaskPage(id)
}

/** Everything that already means something in a name, so that opening it for editing changes nothing. */
private fun recognized(text: String, state: State, task: Task, refs: List<Task>): List<Span> = recognized(text, state.context(task.projectId, task.parentId != null, self = task, refs = refs))

@Composable
private fun TaskContent(task: Task) {
    val ui = ui
    val state = state
    val tones = tones
    val latest by rememberUpdatedState(task)
    val server = ui.space.account.server
    /** A name as it is in the field, where other tasks are `&` and their name. */
    fun typedOf(name: String) = toTyped(name, { Link.taskIn(it, server) }) { ui.current.mentioned(it) }
    var refs by remember(task.id) { mutableStateOf(typedOf(task.content).second) }
    val typed = remember(task.id) { typedOf(task.content).let { (text, refs) -> Typed(text, recognized(text, state, task, refs)) } }
    var description by remember(task.id) { mutableStateOf(task.description) }
    var naming by remember { mutableStateOf<String?>(null) }
    /** The field takes the place of a name with links in it. */
    var renaming by remember { mutableStateOf(false) }
    val nameFocus = remember { FocusRequester() }
    var describing by remember { mutableStateOf<String?>(null) }
    val parsed = remember(typed.text, typed.ignored, state) { parse(typed.text, state.context(task.projectId, task.parentId != null, ignored = typed.ignored, self = task, refs = refs)) }

    fun showName(name: String) {
        val (text, others) = typedOf(name)
        refs = others
        typed.set(text, recognized(text, ui.current, latest, others))
    }
    // Follow edits by others, but not while typing.
    LaunchedEffect(task.content, typedOf(task.content).first) { if (naming == null && typed.text != typedOf(task.content).first) showName(task.content) }
    LaunchedEffect(task.description) { if (describing == null) description = task.description }

    // Also once someone else completed it, which takes it away here. The server still has it then.
    fun saveName() {
        val before = naming ?: return
        naming = null
        val now = ui.current.task(task.id) ?: latest
        if (typed.text == before) return showName(now.content)
        val found = parse(typed.text, ui.current.context(now.projectId, now.parentId != null, ignored = typed.ignored, self = now, refs = refs, link = { linkTo(server, it) })).let { it.copy(content = fitting(it.content)) }
        var input = JsonObject(emptyMap())
        // Typing only details, over the name, keeps the name.
        if (found.content.isNotEmpty() && found.content != now.content) input += jsonOf("content" to found.content)
        if (found.matches.any { it.kind in listOf(Kind.Date, Kind.Time, Kind.Repeat) }) input += json.encodeToJsonElement(reschedule(now.schedule, found, ui.current.today)) as JsonObject
        if (found.priority != null) input += jsonOf("priority" to found.priority)
        if (found.labels.isNotEmpty()) input += jsonOf("labels" to (now.labels + found.labels).distinct())
        if (found.projectId != null && found.projectId != now.projectId) input += jsonOf("project_id" to found.projectId, "section_id" to found.sectionId)
        else if (found.sectionId != null) input += jsonOf("section_id" to found.sectionId)
        if (found.assigneeId != null) input += jsonOf("assignee_id" to found.assigneeId)
        val until = formatWait(found.waitUntil, found.waitsFor, ui.current.today) { ui.current.task(it)?.content }
        if (found.waitUntil != null) input += jsonOf("wait_until" to found.waitUntil)
        if (found.waitsFor != null) input += jsonOf("waits_for" to found.waitsFor)
        if (until.isNotEmpty()) ui.actions.update(listOf(now), "hidden $until") { input }
        else if (input.isNotEmpty()) ui.actions.update(now, input)
        showName(found.content.ifEmpty { now.content })
    }
    fun saveDescription() {
        val before = describing ?: return
        describing = null
        val now = ui.current.task(task.id) ?: latest
        if (description == before) description = now.description
        else if (description.trim() != now.description) ui.actions.update(now, jsonOf("description" to description.trim()))
    }

    val focusManager = LocalFocusManager.current
    // Tapping something else doesn't take the focus away, and return on a real keyboard doesn't always tell.
    fun finishTyping() {
        saveName()
        saveDescription()
        focusManager.clearFocus()
    }
    // It can also go on after that.
    LaunchedEffect(typed.text) {
        val content = ui.current.task(task.id)?.content?.let { typedOf(it).first }
        if (naming == null && content != null && typed.text != content) naming = content
    }

    LaunchedEffect(task.id, task.id in state.data.unread) { if (task.id in state.data.unread) ui.actions.readNoticesOf(task.id) }

    // Others would see a comment, so it's only sent when that is asked for.
    val draft = "comment ${task.id}"
    var comment by remember(task.id) { mutableStateOf(ui.prefs.getString(draft, "").orEmpty()) }
    fun keepComment(text: String) = ui.prefs.edit().apply { if (text.isBlank()) remove(draft) else putString(draft, text) }.apply()
    // Android can end the app in the background, without telling.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        val (name, about) = naming to describing
        saveName()
        saveDescription()
        keepComment(comment)
        // The keyboard can still be there when coming back.
        if (name != null) naming = typed.text
        if (about != null) describing = description
    }
    // However it closes, also when the task is gone.
    DisposableEffect(task.id) {
        onDispose {
            saveName()
            saveDescription()
            keepComment(comment)
            val unsent = comment.trim()
            if (unsent.isNotEmpty()) {
                val from = latest
                if (ui.current.task(from.id) != null) ui.tell("Your comment isn’t sent yet", "Open") { ui.openTask(from.id) }
                else ui.tell("Your comment on “${from.name}” isn’t sent yet", "Send") {
                    ui.prefs.edit().remove(draft).apply()
                    ui.actions.addComment(from, unsent)
                }
            }
        }
    }
    val connection by ui.space.connection.collectAsState()
    LaunchedEffect(task.id, task.commentCount, connection.loads) { ui.space.loadComments(task.id) }

    val above = state.data.ancestorsOf(task)
    val subtasks = state.subtasksOf(task.id)
    val comments = state.data.comments[task.id].orEmpty()
    val held = state.waitingFor(task.id)
    val waiting = !task.isDone && state.isWaiting(task)
    val blocker = state.blockerOf(task)
    val list = rememberLazyListState()
    val groups = rememberGroups(list, if (subtasks.isEmpty()) emptyList() else listOf(Group("subtasks", subtasks, header = { GroupHeader("Subtasks", about = "${subtasks.count { it.isDone }}/${subtasks.size}") }, drop = { ids, _, _ -> ui.actions.reorder(ids) }, ordered = true)), true)

    // It is added above, which can be out of sight.
    var sent by remember { mutableIntStateOf(0) }
    LaunchedEffect(sent) {
        if (sent == 0) return@LaunchedEffect
        repeat(2) { withFrameNanos {} }
        // Before what happened to the task.
        list.animateScrollToItem((list.layoutInfo.totalItemsCount - 2).coerceAtLeast(0))
    }

    Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding().imePadding()) {
        TopBar("", onBack = {
            finishTyping()
            ui.back()
        }) {
            val (previous, next) = ui.neighbor(task.id, -1) to ui.neighbor(task.id, 1)
            if (previous != null || next != null) for ((other, name, turned) in listOf(Triple(previous, "Previous task", 180f), Triple(next, "Next task", 0f))) {
                IconButton(Symbol.Down, name, enabled = other != null, turned = turned) { finishTyping(); ui.replaceTask(task.id, other!!) }
            }
            IconButton(Symbol.More, "Task actions") { finishTyping(); ui.taskActions(task) } }
        LazyColumn(Modifier.weight(1f), list, contentPadding = PaddingValues(sides(), 0.dp, sides(), 24.dp)) {
            item("head") {
                Column {
                    if (above.isNotEmpty()) Row(Modifier.padding(start = 14.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                        for (parent in above) {
                            Text(parent.name, Modifier.weight(1f, false).clip(shapes.small).clickable { ui.openTask(parent.id) }.padding(6.dp), tones.accent, style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Icon(Symbol.Right, tones.muted, 12.dp)
                        }
                    }
                    Row(Modifier.padding(start = 8.dp, end = 20.dp)) {
                        Check(task, task.isDone || task.id in ui.completing, size = 25.dp) {
                            finishTyping()
                            if (task.isDone) return@Check ui.actions.reopen(task)
                            ui.toggle(task)
                            // One that repeats has a next time, and subtasks are part of something.
                            if (task.recurrence == null && task.parentId == null && ui.page == "/task/${task.id}") ui.launch {
                                delay(430)
                                if (ui.page == "/task/${task.id}" && ui.current.task(task.id)?.isDone != false) ui.back()
                            }
                        }
                        if (!renaming && naming == null && hasMarks(task.content)) Row(Modifier.weight(1f)) {
                            TaskName(task.content, Modifier.weight(1f).clip(shapes.small).clickable(onClickLabel = "Edit name") { renaming = true }.padding(top = 8.dp, bottom = 6.dp), style = type.titleLarge, struck = false)
                            // Tapping a link opens it, and there may be nothing else to tap.
                            if (linksIn(task.content).isNotEmpty()) IconButton(Symbol.Edit, "Edit name", size = 18.dp) { renaming = true }
                        } else TaskText(
                            typed, if (naming != null) parsed else Parsed(typed.text), Modifier.weight(1f).padding(top = 8.dp, bottom = 6.dp),
                            focus = nameFocus,
                            onFocus = { if (it) naming = naming ?: typed.text else if (naming != null) { renaming = false; saveName() } },
                        ) { finishTyping() }
                    }
                    if (naming != null) Suggestions(typed, parsed, parsed.projectId ?: task.projectId, task.parentId != null, self = task.id)
                    // It was shown as text until now.
                    LaunchedEffect(renaming) { if (renaming) nameFocus.requestFocus() }
                    if (waiting) WaitNote(task, blocker)
                    Box(Modifier.padding(start = 52.dp, end = 20.dp, bottom = 12.dp)) {
                        if (describing != null || description.isEmpty()) {
                            val focus = remember { FocusRequester() }
                            // It was shown as text until now.
                            LaunchedEffect(Unit) { if (describing != null) focus.requestFocus() }
                            MultilineField(description, { description = it }, "Description", Modifier.fillMaxWidth().padding(vertical = 5.dp), focus, { focused -> if (focused) describing = describing ?: description else if (describing != null) saveDescription() }, mentions = Mentions(task.projectId, task.id))
                        } else Row {
                            Prose(description, Modifier.weight(1f).clip(shapes.small).clickable(onClickLabel = "Edit description") { describing = description }.padding(vertical = 5.dp)) { line -> ui.actions.update(task, jsonOf("description" to toggleBox(description, line))) }
                            // Tapping a link opens it, and there may be nothing else to tap.
                            if (linksIn(description).isNotEmpty()) IconButton(Symbol.Edit, "Edit description", Modifier.offset(x = 12.dp, y = (-6).dp), size = 18.dp) { describing = description }
                        }
                    }
                    Line()
                    Properties(task, ::finishTyping)
                    if (held.isNotEmpty()) {
                        GroupHeader("Waiting for this", held.size)
                        for (other in held) Item(other.name, Symbol.Wait) { ui.openTask(other.id) }
                    }
                }
            }
            groups(groups)
            if (above.size + 1 < MAX_LEVELS) item("add") { AddRow("Add subtask") { ui.addTask(Defaults(task.projectId, parentId = task.id)) } }
            item("comments") { GroupHeader("Comments", comments.size) }
            for (each in comments) item("comment:${each.id}") { CommentRow(task, each, Modifier.animateItem()) }
            item("activity") {
                TaskActivity(task.id)
                val author = task.createdBy?.let { state.data.person(task.projectId, it) }
                val by = if (task.guestName != null) " by ${if (task.guestName.isEmpty()) "a guest" else "${task.guestName} (guest)"}" else if (author != null && state.isShared(task.projectId)) " by ${author.name}" else ""
                Small("Added ${formatMoment(task.createdAt)}$by", Modifier.padding(horizontal = 20.dp, vertical = 10.dp))
            }
        }
        Line()
        DisposableEffect(task.id) { onDispose { ui.barHeights.remove("/task/${task.id}") } }
        Row(Modifier.onSizeChanged { ui.barHeights["/task/${task.id}"] = it.height }.background(tones.background).navigationBarsPadding().padding(horizontal = sides()).padding(start = 14.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Box(Modifier.weight(1f).clip(shapes.large).background(tones.hover).padding(horizontal = 14.dp, vertical = 11.dp).heightIn(max = 130.dp)) { MultilineField(comment, { comment = it }, "Comment", Modifier.fillMaxWidth(), isLimited = true, mentions = Mentions(task.projectId, task.id)) }
            if (comment.isNotBlank()) Box(
                Modifier.size(44.dp).clip(androidx.compose.foundation.shape.CircleShape).background(tones.accent).clickable(role = Role.Button) {
                    ui.actions.addComment(task, comment.trim())
                    comment = ""
                    keepComment("")
                    sent++
                }.semantics { contentDescription = "Send" },
                Alignment.Center,
            ) { Icon(Symbol.Right, tones.onAccent) }
        }
    }
}

@Composable
fun AddRow(text: String, onClick: () -> Unit) = Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(horizontal = 20.dp, vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Icon(Symbol.Plus, tones.accent, 19.dp)
    Text(text, color = tones.muted)
}

@Composable
private fun WaitNote(task: Task, blocker: Task?) {
    val ui = ui
    val today = state.today
    Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().clip(shapes.medium).background(tones.row).clickable { if (blocker != null) ui.openTask(blocker.id) else ui.pickWait(listOf(task)) }.padding(13.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
        Icon(Symbol.Wait, tones.accent, 21.dp)
        Column(Modifier.weight(1f)) {
            if (blocker != null) {
                Small("Waiting for")
                Text(blocker.name, style = type.titleSmall)
            }
            val elsewhere = state.waitsElsewhere(task)
            if (elsewhere) Text("Waiting for a task in another project that you don’t have access to")
            if ((task.waitUntil ?: "") > today) Text("${if (blocker != null || elsewhere) "And until" else "Waiting until"} ${inText(task.waitUntil!!, today)}")
            else if (blocker == null && !elsewhere) Text("Waiting along with the task that this is part of")
        }
        if (blocker != null) Icon(Symbol.Right, tones.muted, 16.dp)
    }
}

@Composable
private fun Property(name: String, /** What it is, to read out. */ value: String, onClick: () -> Unit, lead: @Composable () -> Unit, content: @Composable ColumnScope.() -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(onClickLabel = "Change", role = Role.Button, onClick = onClick).semantics(true) { contentDescription = "$name: $value" }.heightIn(min = 48.dp).padding(horizontal = 20.dp, vertical = 7.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Box(Modifier.width(22.dp), Alignment.Center) { lead() }
    Column(Modifier.weight(1f), content = content)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Properties(task: Task, before: () -> Unit) {
    val ui = ui
    val state = state
    val tones = tones
    val today = state.today
    // What was typed in the name counts for what opens.
    val open = { run: (Task) -> Unit ->
        before()
        run(ui.current.task(task.id) ?: task)
    }
    val project = state.project(task.projectId)
    val section = state.data.sections.find { it.id == task.sectionId }
    val ripe = if (task.isDone) null else ripeness(task.schedule, today)
    Column(Modifier.padding(vertical = 5.dp)) {
        Property("Project", (project?.name ?: "") + (section?.let { " / ${it.name}" } ?: ""), { open { task -> ui.pickProject(task.projectId, task.sectionId) { to, into -> ui.actions.move(listOf(task), to, into) } } }, { ProjectMark(project) }) {
            Text((project?.name ?: "") + (section?.let { " / ${it.name}" } ?: ""), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val color = if (task.isDone || task.dueDate == null || task.isFlexible) tones.text else if (task.dueDate < today) tones.overdue else if (task.dueDate == today) tones.today else tones.text
        val dated = if (ripe != null) "${describeRipeness(task, today)}, ${describeRule(task.recurrence!!)}, around ${inText(task.dueDate!!, today)}" else listOf(formatSchedule(task.schedule, today).ifEmpty { "None" }, task.recurrence?.let(::describeRule).orEmpty()).filter { it.isNotEmpty() }.joinToString()
        Property("Date", dated, { open { task -> ui.pickDate(task.schedule) { change -> ui.reschedule(listOf(task.id), change) } } }, { Icon(Symbol.Calendar, if (task.dueDate == null) tones.muted else color) }) {
            if (ripe != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(describeRipeness(task, today))
                    RipenessBar(ripe)
                }
                Small("${describeRule(task.recurrence!!).replaceFirstChar { it.uppercase() }}, around ${inText(task.dueDate!!, today)}")
            } else if (task.dueDate != null) {
                Text(formatSchedule(task.schedule, today), color = color)
                if (task.recurrence != null) Small(describeRule(task.recurrence).replaceFirstChar { it.uppercase() } + (task.lastDoneAt?.let { ", last done ${agoInDays(localDate(it), today)}" } ?: ""))
            } else Text("Add date", color = tones.muted)
        }
        if (state.isShared(task.projectId)) {
            val assignee = task.assigneeId?.let { state.data.person(task.projectId, it) }
            val next = nextTurn(task, state.membersOf(task.projectId))
            Property(if (next != null) "Turn" else "Assignee", (assignee?.name ?: "Nobody") + (next?.let { ", then ${it.name}" } ?: ""), { open { task -> ui.assign(task) } }, { if (assignee != null) Avatar(assignee.id, assignee.name) else Icon(Symbol.User, tones.muted) }) {
                Text(assignee?.name ?: "Assign", color = if (assignee != null) tones.text else tones.muted)
                if (next != null) Small("then ${next.name}")
            }
        }
        Property("Priority", if (task.priority < 4) PRIORITY_NAMES[task.priority] else "None", { open { task -> ui.pickPriority(task.priority) { ui.actions.update(task, jsonOf("priority" to it)) } } }, { Icon(Symbol.Flag, tones.priority(task.priority), fill = task.priority < 4) }) {
            Text(if (task.priority < 4) PRIORITY_NAMES[task.priority] else "Add priority", color = if (task.priority < 4) tones.text else tones.muted)
        }
        Property("Labels", task.labels.joinToString().ifEmpty { "None" }, { open { task -> ui.pickLabels(task.labels) { labels -> ui.current.task(task.id)?.let { ui.actions.update(it, jsonOf("labels" to labels)) } } } }, { Icon(Symbol.Label, tones.muted) }) {
            if (task.labels.isEmpty()) Text("Add labels", color = tones.muted)
            else FlowRow(horizontalArrangement = Arrangement.spacedBy(9.dp)) { for (label in task.labels) Text("@$label", color = labelColor(label)) }
        }
        if (!task.isDone && (task.waitUntil ?: "") > today || (state.blockerOf(task) != null || state.waitsElsewhere(task))) {
            val until = state.waitText(task)
            Property("Waiting", until, { open { task -> ui.pickWait(listOf(task)) } }, { Icon(Symbol.Wait, tones.muted) }) { Text(until.replaceFirstChar { it.uppercase() }) }
        }
    }
    Line()
}

private fun Ui.taskActions(task: Task) = sheet(project = { task.projectId }) { close ->
    val current = state.task(task.id) ?: return@sheet close()
    val inbox = state.project(current.projectId)?.isInbox == true
    // Not when that is where it was opened from, as going back does the same.
    if (stack.getOrNull(stack.size - 2) != (if (inbox) "/inbox" else "/project/${current.projectId}")) Item(if (inbox) "Go to the inbox" else "Go to project", if (inbox) Symbol.Inbox else Symbol.List) {
        close()
        openProject(current.projectId)
    }
    TaskMenuItems(current, nextTurn(current, state.membersOf(current.projectId))) {
        close()
        it()
    }
}

@Composable
private fun CommentRow(task: Task, comment: Comment, modifier: Modifier = Modifier) {
    val ui = ui
    val state = state
    val name = comment.userName ?: "Former user"
    Row(modifier.fillMaxWidth().padding(start = 20.dp, end = 6.dp, top = 6.dp, bottom = 6.dp), Arrangement.spacedBy(11.dp)) {
        Avatar(comment.userId, name, 29.dp)
        Column(Modifier.weight(1f)) {
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(name, Modifier.weight(1f, false), style = type.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Small(ago(comment.createdAt, now(), state.today))
            }
            Prose(comment.content)
        }
        if (comment.userId == state.me) IconButton(Symbol.More, "Comment actions", size = 17.dp) {
            ui.sheet { close ->
                Item("Edit", Symbol.Edit) {
                    close()
                    ui.editText("Edit comment", comment.content, draft = "edit ${comment.id}", mentions = Mentions(task.projectId, task.id)) { ui.actions.updateComment(task, comment.id, it) }
                }
                Item("Copy", Symbol.Copy) { close(); ui.copy(comment.content) }
                Item("Delete", Symbol.Trash, danger = true) {
                    close()
                    ui.ask("Delete this comment?", quoted(comment.content), "Delete comment") { ui.actions.deleteComment(task, comment.id) }
                }
            }
        }
    }
}

/** Changes every half a minute. */
@Composable
fun now(): Long = produceState(System.currentTimeMillis()) {
    while (true) {
        delay(30_000)
        value = System.currentTimeMillis()
    }
}.value

fun Ui.editText(title: String, value: String, start: String = value, /** What to keep it as when Android ends the app. */ draft: String? = null, mentions: Mentions? = null, done: (String) -> Unit): Unit = sheet(title) { close ->
    var text by remember { mutableStateOf(draft?.let { prefs.getString(it, null) } ?: start) }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { if (draft != null && text.trim() != value) prefs.edit().putString(draft, text).apply() }
    val saved = remember { booleanArrayOf(false) }
    DisposableEffect(Unit) {
        onDispose {
            if (draft != null) prefs.edit().remove(draft).apply()
            if (!saved[0] && text.isNotBlank() && text.trim() != value) tell("That isn’t saved", "Continue") { editText(title, value, text, draft, mentions, done) }
        }
    }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        delay(150)
        runCatching { focus.requestFocus() }
    }
    Column(Modifier.padding(sheetPadding).padding(bottom = 16.dp), Arrangement.spacedBy(12.dp)) {
        Box(Modifier.fillMaxWidth().heightIn(min = 90.dp).border(1.dp, tones.line, shapes.medium).padding(13.dp)) { MultilineField(text, { text = it }, title, Modifier.fillMaxWidth(), focus, mentions = mentions) }
        Button("Save", Modifier.fillMaxWidth(), Weight.Primary, enabled = text.isNotBlank()) {
            saved[0] = true
            close()
            if (text.trim() != value) done(text.trim())
        }
    }
}

/** What happened to a task. Only loads once it is opened. */
@Composable
private fun TaskActivity(id: String, side: Dp = 20.dp) {
    var open by remember { mutableStateOf(false) }
    val turned by animateFloatAsState(if (open) 90f else 0f, label = "fold")
    Column {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { open = !open }.semantics { stateDescription = if (open) "Unfolded" else "Folded" }.padding(side, 13.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Icon(Symbol.Right, tones.muted, 14.dp, modifier = Modifier.rotate(turned))
            Text("Activity", color = tones.muted)
        }
        AnimatedVisibility(open) { ActivityOf(id) }
    }
}

@Composable
private fun ActivityOf(id: String) {
    val state = state
    val feed = feed("/tasks/$id/activity", ActivityPage.serializer(), { it.items to it.nextCursor }) { it.id }
    Column(Modifier.padding(start = 42.dp, end = 20.dp, bottom = 8.dp), Arrangement.spacedBy(6.dp)) {
        val items = feed.items
        for (entry in items.orEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("${who(entry, state.me)} ${describe(entry, state.today, state.me) { state.project(it)?.name }}", Modifier.weight(1f), style = type.bodySmall)
            Small(ago(entry.at, now(), state.today))
        }
        if (items == null) { if (feed.missing) Small("You can see this when you’re connected again.") else Loading() }
        else if (items.isEmpty()) Small("Nothing happened to this task yet.")
        if (feed.more != null) TextLink("Show more", onClick = feed.more)
    }
}

private val commentList = ListSerializer(Comment.serializer())

/** A task that isn't part of the state, as it was completed before. */
@Composable
private fun CompletedTaskPage(id: String) {
    val ui = ui
    val state = state
    val connection by ui.space.connection.collectAsState()
    val (loaded, missing) = loaded("/tasks/$id", Task.serializer(), quiet = true)
    val task = loaded?.takeIf { it.isDone }
    val (comments) = loaded("/tasks/$id/comments", commentList, quiet = true)
    Tinted(task?.projectId) { Column(Modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
        TopBar()
        // An open one can only be from right before the state is loaded again.
        if (task == null) return@Column if (missing || (loaded != null && connection.loaded)) Empty("This task isn’t here", "It was deleted, or you have no access to it.", Mood.Puzzled) else Loading()
        LazyColumn(contentPadding = PaddingValues(20.dp, 0.dp, 20.dp, 40.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            item {
                TaskName(task.content, style = type.titleLarge)
                val where = state.project(task.projectId)
                Small("Completed ${formatMoment(task.completedAt!!)}${where?.let { " · ${it.name}" }.orEmpty()}${task.labels.joinToString("") { " @$it" }}", Modifier.padding(top = 4.dp))
            }
            if (task.description.isNotEmpty()) item { Prose(task.description) }
            for (comment in comments.orEmpty()) item {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(comment.userName ?: "Former user", style = type.labelMedium)
                    Small(formatMoment(comment.createdAt))
                }
                Prose(comment.content)
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                    Button("Reopen", icon = Symbol.Repeat) { ui.actions.reopen(task) }
                    Button("Delete", icon = Symbol.Trash, kind = Weight.Danger) { ui.delete(listOf(task)); ui.leave("/task/$id") }
                }
            }
            item { TaskActivity(id, 0.dp) }
        }
    } }
}
