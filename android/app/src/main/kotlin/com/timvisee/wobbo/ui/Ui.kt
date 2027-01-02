// What is on screen: pages, the sheets on top of them, and messages.

package com.timvisee.wobbo.ui

import androidx.compose.runtime.mutableIntStateOf
import kotlinx.serialization.Serializable
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.Task
import com.timvisee.wobbo.data.Accounts
import com.timvisee.wobbo.data.Actions
import com.timvisee.wobbo.data.Message
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.data.State
import com.timvisee.wobbo.data.descendantsOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

val LocalUi = compositionLocalOf<Ui> { error("There is no account") }
val LocalState = compositionLocalOf<State> { error("There is no account") }
val ui: Ui @Composable get() = LocalUi.current
val state: State @Composable get() = LocalState.current

/** Pages that are a tab in the bar at the bottom. */
val TABS = listOf("/today", "/upcoming", "/search", "/browse")

class SheetEntry(val title: String?, /** Takes all of the height. */ val full: Boolean, /** What it's about, to have the same tint. */ val project: () -> String?, val content: @Composable ColumnScope.(close: () -> Unit) -> Unit) {
    var onClosed: () -> Unit = {}
    /** For a new task, which keeps what is typed. */
    var adds = false
}
class Question(val title: String, val text: String, val button: String, val danger: Boolean, val run: () -> Unit)
class Toast(val message: Message, val seconds: Int, val action: String? = null, val run: () -> Unit = {}) {
    /** Whether its button was pressed. */
    var used = false
}

/** What to start a new task with. */
@Serializable
data class Defaults(
    val projectId: String? = null, val sectionId: String? = null, val parentId: String? = null, val dueDate: String? = null, val priority: Int = 4,
    val assigneeId: String? = null, val labels: List<String> = emptyList(), val text: String = "", val description: String = "",
    /** The task that it goes above. */
    val before: String? = null,
    /** Of a list that was shared from another app. */
    val title: String? = null,
)

@Stable
class Ui(val context: Context, val space: Space, private val scope: CoroutineScope, /** Pages by the path that they have on the website. */ val stack: SnapshotStateList<String>) {
    val accounts: Accounts get() = context.app.accounts
    val actions = Actions(space)
    val prefs = context.getSharedPreferences("account ${space.id}", Context.MODE_PRIVATE)
    /** What there is right now, for when something happens. What is on screen has to follow `state` instead. */
    val current get() = space.state.value
    val origins = Origins(this)

    /** The last of what isn't part of the state, by its address. To show right away when going back. */
    val loaded = object : LinkedHashMap<String, Any>() { override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Any>?) = size > 30 }
    val planning = Planning(this)
    /** Whether they just asked how to use a demo on another device, for the settings to show that. */
    var demoDevicesWanted by mutableStateOf(false)
    /** Of what is at the bottom of each page, which messages stay above. The one that was left is there for a moment longer. */
    val barHeights = mutableStateMapOf<String, Int>()

    fun launch(block: suspend CoroutineScope.() -> Unit): Job = scope.launch(block = block)

    // Pages.

    val page: String get() = stack.last()
    fun open(path: String) {
        val target = if (path == "/") "/${current.settings.home}" else path
        if (target == page) return
        clearSelection()
        // Going to where it came from isn't another step.
        if (stack.size > 1 && stack[stack.size - 2] == target) back()
        else if (target in TABS) tab(target)
        else stack += target
    }
    fun openTask(id: String) = open("/task/$id")

    /** The list that a task was opened from, to go on with the next one. */
    private val around = HashMap<String, List<String>>()
    fun openTask(id: String, list: List<String>) {
        // Grouped by label, one can be there more than once.
        around[id] = list.distinct()
        openTask(id)
    }
    /** Another task in the same list, when that is still there. */
    fun neighbor(id: String, by: Int): String? {
        val list = around[id] ?: return null
        val at = list.indexOf(id)
        return generateSequence(at + by) { it + by }.takeWhile { at >= 0 && it in list.indices }.map { list[it] }.firstOrNull { current.task(it)?.isDone == false }
    }
    /** Go on with another task, in place of this one. */
    fun replaceTask(id: String, next: String) {
        if (page != "/task/$id") return
        around[next] = around[id].orEmpty()
        stack[stack.lastIndex] = "/task/$next"
    }
    fun openProject(id: String) = open(if (current.project(id)?.isInbox == true) "/inbox" else "/project/$id")

    /** Changes when the tab that is open is tapped, to go back to the top. */
    var tops by mutableIntStateOf(0)
        private set
    fun tab(path: String) {
        clearSelection()
        if (path == page) tops++
        val home = homeTab
        stack.clear()
        // Back always ends at the start page.
        if (path != home) stack += home
        stack += path
    }
    val homeTab get() = "/${current.settings.home}"
    fun back() {
        clearSelection()
        if (stack.size > 1) stack.removeAt(stack.lastIndex)
    }
    fun leave(path: String) {
        if (page == path) back()
        stack.removeAll { it == path }
        if (stack.isEmpty()) stack += homeTab
    }

    // Things on top.

    val sheets = mutableStateListOf<SheetEntry>()
    fun sheet(title: String? = null, full: Boolean = false, project: () -> String? = { null }, content: @Composable ColumnScope.(close: () -> Unit) -> Unit) {
        sheets += SheetEntry(title, full, project, content)
    }

    /** After the sheet that was just opened goes away. */
    fun onSheetClosed(run: () -> Unit) {
        sheets.last().onClosed = run
    }

    /** For something else that opens, such as from a notification. */
    fun closeSheets() {
        question = null
        val open = sheets.toList()
        sheets.clear()
        // Some only do what was chosen once they close.
        for (entry in open.reversed()) entry.onClosed()
    }

    var question by mutableStateOf<Question?>(null)
    fun ask(title: String, text: String, button: String, danger: Boolean = true, run: () -> Unit) {
        question = Question(title, text, button, danger, run)
    }

    private var shownToast by mutableStateOf<Toast?>(null)
    var toast: Toast?
        get() = shownToast
        set(value) {
            val before = shownToast
            shownToast = value
            if (before != null && before !== value && !before.used) before.message.gone()
        }
    fun show(message: Message) {
        toast = Toast(message, if (message.undo != null || message.error) 8 else 4, if (message.undo != null) "Undo" else null) { message.undo?.invoke() }
    }
    fun tell(text: String, action: String? = null, run: () -> Unit = {}) {
        toast = Toast(Message(text), if (action != null) 6 else 4, action, run)
    }

    // Tasks.

    val selection = mutableStateListOf<String>()
    fun clearSelection() = selection.clear()
    fun toggleSelected(id: String) {
        if (!selection.remove(id)) selection += id
    }
    /** Those that are still there. */
    fun selected(state: State): List<Task> = selection.mapNotNull(state::task).filter { !it.isDone }

    /** Whether subtasks are shown, for tasks where someone chose. This device remembers it. */
    val unfolded = mutableStateMapOf<String, Boolean>().apply {
        for (each in prefs.getStringSet("unfolded tasks", emptySet()).orEmpty()) put(each.drop(1), each[0] == '+')
    }
    fun unfold(id: String, shown: Boolean) {
        unfolded[id] = shown
        // Without those that are done or gone.
        unfolded.keys.filter { current.task(it) == null }.forEach(unfolded::remove)
        prefs.edit().putStringSet("unfolded tasks", unfolded.map { (id, shown) -> (if (shown) "+" else "-") + id }.toSet()).apply()
    }
    /** When something else becomes usual. */
    fun forgetFolding(sections: Boolean) {
        if (!sections) unfolded.clear()
        prefs.edit().apply {
            if (sections) prefs.all.keys.filter { it.startsWith("folded ") || it.startsWith("opened ") }.forEach(::remove) else remove("unfolded tasks")
        }.apply()
    }

    /** Tasks that were just added here, which light up for a moment. */
    val fresh = mutableStateMapOf<String, Unit>()
    fun markFresh(ids: List<String>) {
        if (ids.size > 30) return
        ids.forEach { fresh[it] = Unit }
        launch {
            delay(1700)
            ids.forEach(fresh::remove)
        }
    }

    /** Completing shows a short animation first. */
    val completing = mutableStateMapOf<String, Job>()
    fun toggle(task: Task) {
        if (task.isDone) return actions.reopen(task)
        completing.remove(task.id)?.let { return it.cancel() }
        completing[task.id] = launch {
            delay(420)
            finish(task.id)
        }
    }
    private fun finish(id: String) {
        completing.remove(id) ?: return
        current.task(id)?.takeIf { !it.isDone }?.let { actions.complete(listOf(it)) }
    }
    /** Nothing may be lost when the app closes. */
    fun finishAll() = completing.keys.toList().forEach { id ->
        completing[id]?.cancel()
        finish(id)
    }

    fun delete(tasks: List<Task>) {
        val gone = tasks.flatMap { listOf(it) + current.data.descendantsOf(it.id) }.map { "/task/${it.id}" }.toSet()
        actions.delete(tasks)
        while (stack.size > 1 && page in gone) stack.removeAt(stack.lastIndex)
        stack.removeAll { it in gone }
    }

    // The rest of the device.

    private val tabs by lazy { CustomTabsIntent.Builder().setShowTitle(true).build() }

    /** Open a page of the website, for what isn't in the app. */
    fun web(path: String) = link("${space.account.server}$path${if ('?' in path) '&' else '?'}from=app&user=${space.account.userId}")
    fun link(url: String) {
        com.timvisee.wobbo.data.Link.taskIn(url, space.account.server)?.let { return openTask(it) }
        com.timvisee.wobbo.data.Link.pageIn(url, space.account.server)?.let { return open(it) }
        val uri = Uri.parse(url)
        try {
            if (uri.scheme == "http" || uri.scheme == "https") tabs.launchUrl(context, uri)
            else context.startActivity(Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (error: android.content.ActivityNotFoundException) {
            tell("There is no app to open this")
        }
    }

    fun copy(text: String, done: String = "Copied") {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Wobbo", text))
        // Newer versions of Android show it themselves.
        if (android.os.Build.VERSION.SDK_INT < 33) tell(done)
    }
    fun share(text: String) = context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))
}

/** Which project a template was made from or is being changed in. Remembered on this device. */
class Origins(private val ui: Ui) {
    @kotlinx.serialization.Serializable
    data class Origin(val template: String, val day: String, /** The project is only there to change the template. */ val editing: Boolean = false, val given: Map<String, com.timvisee.wobbo.core.Given> = emptyMap(), /** The server knows that too, so it decides until when. */ val told: Boolean = false)

    private val type = kotlinx.serialization.builtins.MapSerializer(kotlinx.serialization.serializer<String>(), Origin.serializer())
    private var all by mutableStateOf(runCatching { com.timvisee.wobbo.core.json.decodeFromString(type, ui.prefs.getString("origins", null) ?: "{}") }.getOrDefault(emptyMap()))

    init {
        update(all)
        ui.space.onLoaded = { data -> ui.launch { follow(data) } }
    }

    /** Someone can have kept the project on another device. */
    private fun follow(data: com.timvisee.wobbo.core.Data) {
        val next = all.mapValues { (id, origin) ->
            val project = data.projects.find { it.id == id }
            when {
                !origin.editing || project == null -> origin
                project.editing != null -> origin.copy(told = true)
                else -> origin.copy(editing = !origin.told)
            }
        }
        if (next != all) update(next)
    }

    operator fun get(projectId: String): Origin? = all[projectId] ?: ui.current.project(projectId)?.editing?.let { Origin(it.template, it.day, true, it.given) }
    operator fun set(projectId: String, origin: Origin?) = update(if (origin == null) all - projectId else all + (projectId to origin))
    fun editing(templateId: String): String? = ui.current.data.projects.find { project -> this[project.id]?.let { it.editing && it.template == templateId } == true }?.id

    private fun update(next: Map<String, Origin>) {
        all = next
        ui.space.setDrafts(next.filterValues { it.editing }.keys)
        ui.prefs.edit().putString("origins", com.timvisee.wobbo.core.json.encodeToString(type, next)).apply()
    }
}
