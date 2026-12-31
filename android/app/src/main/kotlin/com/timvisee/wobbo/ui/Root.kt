// Everything around the pages.

package com.timvisee.wobbo.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.app
import com.timvisee.wobbo.data.isLocal
import com.timvisee.wobbo.data.lacksLocalNetwork
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.Connection
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The page for a path, which is the same as on the website. */
@Composable
private fun PageAt(path: String) {
    val parts = path.trim('/').split('/')
    val rest = parts.getOrNull(1)
    when (parts[0]) {
        "today" -> TodayPage()
        "upcoming" -> UpcomingPage()
        "search" -> SearchPage()
        "browse" -> BrowsePage()
        "inbox" -> ProjectPage("inbox")
        "project" -> ProjectPage(rest.orEmpty())
        "task" -> TaskPage(rest.orEmpty())
        "label" -> LabelPage(android.net.Uri.decode(rest.orEmpty()))
        "assigned" -> AssignedPage()
        "waiting" -> WaitingPage()
        "completed" -> CompletedPage(android.net.Uri.decode(rest.orEmpty()))
        "plan" -> PlanPage()
        "trash" -> TrashPage()
        "statistics" -> StatisticsPage()
        "activity" -> ActivityPage(rest)
        "notices" -> NoticesPage()
        "settings" -> SettingsPage(rest.orEmpty())
        else -> TodayPage()
    }
}

/** Pages with a button to add a task. */
private val ADDING = setOf("today", "upcoming", "browse", "inbox", "project", "label", "assigned", "waiting")

/** What a new task on a page starts with. */
private fun Ui.defaults(): Defaults {
    val parts = page.trim('/').split('/')
    val rest = parts.getOrNull(1)
    return when (parts[0]) {
        "today", "plan" -> Defaults(dueDate = state.today)
        "project" -> Defaults(projectId = rest?.takeIf { state.project(it) != null })
        "assigned" -> Defaults(assigneeId = state.me)
        "label" -> Defaults(labels = listOf(android.net.Uri.decode(rest.orEmpty())))
        else -> Defaults()
    }
}

/** Everything for someone who is signed in. */
@Composable
fun Main(ui: Ui) {
    val state by ui.space.state.collectAsState()
    val settings = state.settings
    Formatting.hour12 = when (settings.timeFormat) { "12" -> true; "24" -> false; else -> null }
    val dark = isDark(Device.theme)
    WobboTheme(settings.look ?: Appearance(), dark, state.accent, Device.colors) {
        CompositionLocalProvider(LocalUi provides ui, LocalState provides state) {
            LaunchedEffect(ui) { ui.space.messages.collect(ui::show) }
            DisposableEffect(ui) { onDispose { ui.finishAll() } }
            BackHandler(ui.stack.size > 1 || ui.selection.isNotEmpty()) { if (ui.selection.isNotEmpty()) ui.clearSelection() else ui.back() }
            Column(Modifier.fillMaxSize().background(tones.background)) {
                Box(Modifier.weight(1f)) {
                    Pages(ui)
                    val canAdd = ui.selection.isEmpty() && ui.page.trim('/').substringBefore('/') in ADDING
                    Column(Modifier.align(Alignment.BottomCenter)) {
                        if (ui.sheets.isEmpty()) ToastHost(ui, canAdd)
                    }
                    if (canAdd) AddButton { ui.addTask(ui.defaults()) }
                }
                Status(ui)
                if (ui.selection.isNotEmpty()) SelectionBar()
                else if (!ui.page.startsWith("/task/")) TabBar(ui)
            }
            Sheets(ui)
        }
    }
}

@Composable
private fun Pages(ui: Ui) {
    val saved = rememberSaveableStateHolder()
    var depth by remember { mutableIntStateOf(ui.stack.size) }
    val deeper = ui.stack.size >= depth
    LaunchedEffect(ui.stack.size) { depth = ui.stack.size }
    // What was left behind starts over.
    val known = remember { mutableSetOf<String>() }
    LaunchedEffect(ui.stack.toList()) {
        for (path in known - ui.stack.toSet() - TABS.toSet()) saved.removeState(path)
        known.retainAll(ui.stack.toSet())
        known += ui.stack
    }
    AnimatedContent(ui.page, transitionSpec = {
        if (targetState in TABS && initialState in TABS) fadeIn(tween(140)) togetherWith fadeOut(tween(90))
        else if (deeper) (slideInHorizontally(tween(240)) { it / 5 } + fadeIn(tween(200))) togetherWith fadeOut(tween(160))
        else fadeIn(tween(200)) togetherWith (slideOutHorizontally(tween(240)) { it / 5 } + fadeOut(tween(160)))
    }, label = "page") { path -> saved.SaveableStateProvider(path) { PageAt(path) } }
}

@Composable
private fun BoxScope.AddButton(onClick: () -> Unit) {
    val tones = tones
    val haptics = LocalHapticFeedback.current
    val shape = shapes.extraLarge
    Box(
        Modifier.align(Alignment.BottomEnd).padding(18.dp).size(58.dp).shadow(6.dp, shape).clip(shape).background(tones.accent).clickable(role = Role.Button) {
            haptics.performHapticFeedback(HapticFeedbackType.ContextClick)
            onClick()
        }.semantics { contentDescription = "Add task" },
        Alignment.Center,
    ) { Icon(Symbol.Plus, tones.onAccent, 27.dp) }
}

@Composable
private fun TabBar(ui: Ui) {
    val tones = Tones(LocalStyle.current.side.palette)
    val state = state
    val today = remember(state) { state.forPage(Page.Today, state.available).count { it.dueDate != null && it.dueDate <= state.today && !it.isFlexible } }
    Row(Modifier.fillMaxWidth().background(tones.background).navigationBarsPadding().height(60.dp)) {
        for ((path, title, icon) in listOf(Triple("/today", "Today", Symbol.Today), Triple("/upcoming", "Upcoming", Symbol.Upcoming), Triple("/search", "Search", Symbol.Search), Triple("/browse", "Browse", Symbol.Menu))) {
            val chosen = ui.stack.lastOrNull { it in TABS } == path && (ui.page == path || path != "/today" || ui.stack.size == 1)
            val color = if (chosen) tones.accent else tones.muted
            Column(Modifier.weight(1f).fillMaxHeight().selectable(chosen, role = Role.Tab) { ui.tab(path) }, Arrangement.Center, Alignment.CenterHorizontally) {
                Box {
                    Icon(icon, color, 23.dp)
                    val dot = (path == "/browse" && state.data.unread.isNotEmpty())
                    if (dot) Dot(tones.danger, 8.dp, Modifier.align(Alignment.TopEnd).offset(3.dp, (-2).dp))
                    if (path == "/today" && today > 0) Text("$today", Modifier.align(Alignment.TopEnd).offset(17.dp, (-5).dp).widthIn(min = 14.dp), color, style = type.labelSmall)
                }
                Text(title, color = color, style = type.labelSmall, maxLines = 1)
            }
        }
    }
}

// On top.

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Sheets(ui: Ui) {
    for (entry in ui.sheets.toList()) key(entry) {
        val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        val scope = rememberCoroutineScope()
        val gone = {
            if (ui.sheets.remove(entry)) entry.onClosed()
        }
        val close: () -> Unit = {
            // Whatever comes next doesn't have to wait for this.
            scope.launch { sheet.hide() }.invokeOnCompletion { gone() }
        }
        ModalBottomSheet(gone, sheetState = sheet, containerColor = tones.raised, contentColor = tones.text) {
            Column(Modifier.fillMaxWidth().then(if (entry.full) Modifier.heightIn(min = 420.dp) else Modifier).verticalScroll(rememberScrollState()).padding(bottom = 10.dp)) {
                if (entry.title != null) Text(entry.title, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 10.dp).semantics { contentDescription = entry.title }, style = type.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
                entry.content(this, close)
                // It would be behind this.
                if (entry === ui.sheets.lastOrNull()) ToastHost(ui, false)
            }
        }
    }
    ui.question?.let { question ->
        AlertDialog(
            { ui.question = null },
            { TextLink(question.button, color = if (question.danger) tones.danger else tones.accent, style = type.labelLarge) { ui.question = null; question.run() } },
            dismissButton = { TextLink("Cancel", color = tones.muted, style = type.labelLarge) { ui.question = null } }, title = { Text(question.title, style = type.titleLarge) }, text = { Text(question.text, style = type.bodyMedium) }, containerColor = tones.raised,
        )
    }
}

@Composable
private fun ToastHost(ui: Ui, bar: Boolean) {
    val toast = ui.toast
    var last by remember { mutableStateOf(toast) }
    if (toast != null) last = toast
    LaunchedEffect(toast) {
        if (toast == null) return@LaunchedEffect
        delay(toast.seconds * 1000L)
        if (ui.toast === toast) ui.toast = null
    }
    AnimatedVisibility(toast != null, enter = slideInVertically { it / 2 } + fadeIn(), exit = slideOutVertically { it / 2 } + fadeOut()) {
        val shown = last ?: return@AnimatedVisibility
        val tones = tones
        // The other way around, so that it stands out.
        val background = if (shown.message.error) tones.danger else tones.text
        Row(
            Modifier.padding(start = 14.dp, end = if (bar) 88.dp else 14.dp, bottom = 20.dp).fillMaxWidth().shadow(6.dp, shapes.medium).clip(shapes.medium).background(background).clickable(onClickLabel = "Dismiss") { ui.toast = null }.semantics { liveRegion = LiveRegionMode.Polite }.padding(start = 16.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(shown.message.text, Modifier.weight(1f).padding(vertical = 13.dp), tones.background, style = type.bodyMedium, maxLines = 4, overflow = TextOverflow.Ellipsis)
            if (shown.action != null) Text(shown.action, Modifier.clip(shapes.small).clickable(role = Role.Button) { ui.toast = null; shown.run() }.padding(12.dp), tones.background, style = type.labelLarge)
        }
    }
}

/** What someone should know about the connection, and other news. */
@Composable
private fun Status(ui: Ui) {
    val state = state
    val connection by ui.space.connection.collectAsState()
    val problems by ui.space.problems.collectAsState()
    val server = state.data.server
    fun statusOf(connection: Connection) = when {
        !connection.online -> "offline"
        connection.closed != null || server.maintenance != null -> "closed"
        connection.stuck != null -> "stuck"
        connection.waiting > 0 -> "sending"
        else -> null
    }
    val current = statusOf(connection)
    var status by remember { mutableStateOf<String?>(null) }
    // Most of the time the connection is back, or everything is sent, before anyone has to know about it.
    LaunchedEffect(current) {
        if (current == "offline" || current == "sending") delay(2000)
        status = current
    }
    var seen by remember { mutableStateOf(ui.prefs.getString("announcement", "").orEmpty()) }
    var seenProblems by remember { mutableStateOf(ui.prefs.getString("problems", "").orEmpty()) }
    // Such as for an account from before Android 17, or when someone took it back.
    val allow = rememberLocalNetwork()
    val kept by produceState(false, status) { value = status == "offline" && ui.context.lacksLocalNetwork() && isLocal(ui.space.account.server) }
    val waiting = if (connection.waiting == 1) "1 change is" else "${connection.waiting} changes are"

    @Composable
    fun Note(icon: Symbol, title: String, text: String, action: String? = null, run: () -> Unit = {}, dismiss: (() -> Unit)? = null) = Row(Modifier.fillMaxWidth().background(tones.hover).padding(start = 16.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
        Icon(icon, tones.muted, 16.dp)
        Small(listOf(title, text).filter { it.isNotEmpty() }.joinToString(" "), Modifier.weight(1f).padding(vertical = 8.dp), tones.text)
        if (action != null) TextLink(action, onClick = run)
        if (dismiss != null) IconButton(Symbol.Close, "Dismiss", Modifier.size(38.dp), size = 15.dp, onClick = dismiss)
    }
    Column {
        when (status) {
            "offline" -> if (connection.blocked) Note(Symbol.Offline, "Offline.", "Something between this device and the server asks you to sign in.", "Open", { ui.web("/") })
            else if (kept) Note(Symbol.Offline, "Offline.", "Android doesn’t let Wobbo reach your server, which is on the local network.", "Allow", {
                // Android doesn't ask again after a second no.
                ui.launch { if (allow()) ui.space.synchronizeSoon() else ui.context.openAppSettings() }
            })
            else Note(Symbol.Offline, "Offline.", if (connection.waiting > 0) "$waiting saved on this device and will sync later." else "You can keep working, changes will sync later.")
            "closed" -> Note(Symbol.Lock, "Maintenance.", (connection.closed ?: server.maintenance).orEmpty() + if (connection.waiting > 0) " $waiting saved on this device until then." else "")
            "stuck" -> connection.stuck?.let { stuck ->
                val name = stuck.change.name
                Note(Symbol.Offline, "The server has a problem.", "$waiting saved on this device, and sent again soon.", if (stuck.attempts > 3) "Skip" else null, {
                    ui.ask(if (name != null) "Skip the change to ${quoted(name)}?" else "Skip this change?", "It’s lost then, so that the rest can be saved.", "Skip change") { ui.launch { ui.space.skipStuck() } }
                })
            }
            "sending" -> Note(Symbol.Repeat, "Sending.", "$waiting saved on this device until then.")
        }
        val key = server.problems.joinToString { "${it.name} ${it.since}" }
        if (key.isNotEmpty() && key != seenProblems) Note(Symbol.Shield, server.problems[0].title + (if (server.problems.size > 1) ", and ${server.problems.size - 1} more" else "") + ".", "", "See what’s wrong", { ui.web("/admin") }) {
            seenProblems = key
            ui.prefs.edit().putString("problems", key).apply()
        }
        if (server.announcement.isNotEmpty() && server.announcement != seen) Note(Symbol.Bell, "", server.announcement) {
            seen = server.announcement
            ui.prefs.edit().putString("announcement", seen).apply()
        }
        for (problem in problems.take(2)) Note(Symbol.Offline, "", problem.text, if (problem.content != null) "Copy text" else null, { problem.content?.let(ui::copy) }) { ui.space.dismiss(problem) }
        if (problems.size > 2) TextLink("Dismiss all ${problems.size} messages", Modifier.padding(horizontal = 12.dp)) { problems.forEach(ui.space::dismiss) }
    }
}

// Accounts.

fun Ui.accountSheet() = sheet("Accounts") { close ->
    val all by accounts.all.collectAsState()
    for (account in all.orEmpty()) Item(account.name, about = "${account.email} · ${account.server.substringAfter("://")}${if (account.session == null) " · Signed out" else ""}", chosen = account.id == space.id, lead = { Avatar(account.userId, account.name, 34.dp) }) {
        close()
        if (account.id != space.id) launch { accounts.open(account.id) }
    }
    Item("Add account", Symbol.Plus) { close(); Welcoming.adding = true }
    Sep()
    Item("Account settings", Symbol.User) { close(); open("/settings/account") }
    Item("Sign out", Symbol.Logout) { close(); askSignOut() }
}

fun Ui.askSignOut() {
    val waiting = space.connection.value.waiting
    val app = context.app
    ask("Sign out of ${space.account.server.substringAfter("://")}?", if (waiting > 0) "${plural(waiting, "change")} on this device can’t be sent anymore, and will be lost." else "Your tasks stay on the server, and are removed from this device.", "Sign out", waiting > 0) {
        app.scope.launch { app.accounts.remove(space) }
    }
}
