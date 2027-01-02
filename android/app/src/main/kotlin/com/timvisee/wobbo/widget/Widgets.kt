// Tasks on the home screen, to check off or open.

package com.timvisee.wobbo.widget

import android.app.Activity
import android.app.ActivityOptions
import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import androidx.compose.ui.graphics.toArgb
import com.timvisee.wobbo.MainActivity
import com.timvisee.wobbo.R
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.Actions
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.data.State
import com.timvisee.wobbo.data.sectionsOf
import com.timvisee.wobbo.notify.SyncWorker
import com.timvisee.wobbo.notify.run
import com.timvisee.wobbo.ui.Device
import com.timvisee.wobbo.ui.TodayLists
import com.timvisee.wobbo.ui.palettesFor
import com.timvisee.wobbo.ui.toColor
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable

/** Nobody scrolls further than this in a widget, and everything in it is sent to another app. */
private const val MAX_LINES = 150
/** How long what was checked off stays after the last tap, to take that back. The list moves up after
 * that, which shouldn't happen right before someone taps the next one. */
private const val STAYS_MS = 8_000L

/** What a widget has below each other. */
sealed interface Line
class Header(val title: String) : Line
class Row(val task: Task, val due: String, val urgency: Urgency, val project: String, val done: Boolean) : Line
enum class Urgency { Late, Today, Later }

/** What a widget is about. The one for today is for the account that was used last, others keep theirs. */
@Serializable
data class Choice(val account: String?, val page: String)

/** What is on a page, in the same order as there. Nothing when that page isn't there (anymore). */
class Content(val title: String, val tint: String?, val groups: List<Pair<String, List<Task>>>, val empty: String, val showProject: Boolean = true)

fun contentOf(state: State, page: String): Content? {
    val today = state.today
    fun list(title: String, kind: Page, tasks: List<Task>): Content {
        val view = state.viewOf(kind)
        return Content(title, null, state.groupsOf(if (view.waiting) tasks else tasks.filter { !state.isWaiting(it) }, view).map { it.title to it.tasks }, "Nothing here")
    }
    val rest = page.substringAfterLast('/')
    return when {
        page == "/today" -> TodayLists(state).let { Content("Today", null, listOf("" to it.overdue + it.now + it.good), "Nothing left for today") }
        page == "/upcoming" -> {
            val view = state.viewOf(Page.Upcoming)
            val dated = state.forPage(Page.Upcoming, if (view.waiting) state.open else state.available).filter { it.dueDate != null }.sortedWith(comparatorOf(view.sort))
            val (late, ahead) = dated.partition { isOverdue(it, today) }
            val days = ahead.groupBy { maxOf(it.dueDate!!, today) }.toSortedMap().map { (day, tasks) -> formatDate(day, today) to tasks }
            Content("Upcoming", null, listOf("Overdue" to late) + days, "Nothing is planned")
        }
        page == "/assigned" -> list("Assigned to me", Page.Assigned, state.open.filter { it.assigneeId == state.me })
        page.startsWith("/label/") -> Uri.decode(rest).takeIf { it in state.labels }?.let { name -> list("@$name", Page.Label, state.open.filter { name in it.labels }) }
        else -> {
            val project = state.activeProjects.find { if (page == "/inbox") it.isInbox else it.id == rest } ?: return null
            val view = state.viewOf(Page.Project, project)
            val tasks = state.open.filter { it.projectId == project.id && it.parentId == null && (view.waiting || !state.isWaiting(it)) }.sortedWith(comparatorOf(view.sort))
            val groups = if (view.group == GroupBy.Section) listOf("" to tasks.filter { it.sectionId == null }) + state.data.sectionsOf(project.id).map { section -> section.name to tasks.filter { it.sectionId == section.id } }
            else state.groupsOf(tasks, view, project).map { it.title to it.tasks }
            val look = project.look?.takeIf { state.settings.looks }
            Content(listOfNotNull(look?.emoji, project.name).joinToString(" "), look?.tint, groups, "Nothing left to do", showProject = false)
        }
    }?.let { found -> Content(found.title, found.tint, found.groups.filter { it.second.isNotEmpty() }, found.empty, found.showProject) }
}

private val PROVIDERS = listOf(TodayWidget::class.java, ListWidget::class.java, AddWidget::class.java)
private const val CHOICES = "widgets"

object Widgets {
    /** What was just checked off, and how to undo that. */
    private class Checked(val account: String, val task: Task, val undo: () -> Unit)
    private val checked = LinkedHashMap<String, Checked>()
    private var updating: Job? = null
    private var clearing: Job? = null

    private fun idsOf(context: Context, provider: Class<*>) = AppWidgetManager.getInstance(context)?.getAppWidgetIds(ComponentName(context, provider)) ?: IntArray(0)
    private fun ids(context: Context) = PROVIDERS.flatMap { idsOf(context, it).toList() }.toIntArray()

    private fun choices(context: Context) = context.getSharedPreferences(CHOICES, Context.MODE_PRIVATE)
    fun choose(context: Context, id: Int, choice: Choice) = choices(context).edit().putString("$id", json.encodeToString(Choice.serializer(), choice)).apply()
    fun forget(context: Context, ids: IntArray) = choices(context).edit().apply { ids.forEach { remove("$it") } }.apply()
    fun choiceOf(context: Context, id: Int): Choice? = choices(context).getString("$id", null)?.let { runCatching { json.decodeFromString(Choice.serializer(), it) }.getOrNull() }

    /** Changes often follow each other. */
    fun updateSoon(context: Context) = synchronized(this) {
        if (updating?.isActive == true) return@synchronized
        updating = context.app.scope.launch {
            delay(300)
            synchronized(this@Widgets) { updating = null }
            update(context)
        }
    }

    /** One at a time, so that the latest is what stays. */
    private val turns = Mutex()
    private val checking = Mutex()

    suspend fun update(context: Context, ids: IntArray = ids(context)): Unit = turns.withLock {
        if (ids.isEmpty()) return
        context.app.accounts.start()
        val manager = AppWidgetManager.getInstance(context)
        val adds = idsOf(context, AddWidget::class.java).toSet()
        val lists = idsOf(context, ListWidget::class.java).toSet()
        for (id in ids) manager.updateAppWidget(id, if (id in adds) button(context, id) else frame(context, id, id in lists))
        @Suppress("DEPRECATION")
        manager.notifyAppWidgetViewDataChanged(ids.filter { it !in adds }.toIntArray(), R.id.list)
        planTomorrow(context)
    }

    private fun linesOf(account: String, state: State, page: String): Pair<Content, List<Line>>? {
        val hour12 = when (state.settings.timeFormat) { "12" -> true; "24" -> false; else -> Formatting.device12 }
        // Those that were checked off stay where they were.
        val before = synchronized(checked) { checked.filterValues { it.account == account }.mapValues { it.value.task } }
        val shown = if (before.isEmpty()) state else State(state.data.copy(tasks = state.data.tasks.map { before[it.id] ?: it } + before.values.filter { state.task(it.id) == null }), state.today, state.drafts)
        val content = contentOf(shown, page) ?: return null
        return content to content.groups.flatMap { (title, tasks) ->
            listOfNotNull(Header(title).takeIf { title.isNotEmpty() }) + tasks.map { task ->
                val late = isOverdue(task, state.today)
                val time = task.dueTime?.takeIf { !task.isFlexible }?.let { formatTime(it, hour12) }.orEmpty()
                // What the page or the header says already is left out.
                val day = if (task.isFlexible && page != "/upcoming") describeRipeness(task, state.today, short = true) else task.dueDate?.takeIf { late || (page != "/today" && page != "/upcoming") }?.let { formatDate(it, state.today) }.orEmpty()
                Row(task, "$day $time".trim(), if (late) Urgency.Late else if (!task.isFlexible && task.dueDate != null && task.dueDate <= state.today) Urgency.Today else Urgency.Later, if (content.showProject) state.project(task.projectId)?.name.orEmpty() else "", task.id in before)
            }
        }
    }

    /** For which account it is, and what it shows. */
    class Shown(val space: Space?, val choice: Choice?, val content: Content?, val lines: List<Line>)

    suspend fun shownIn(context: Context, id: Int, chosen: Boolean): Shown {
        context.app.accounts.start()
        val choice = if (chosen) choiceOf(context, id) else Choice(null, "/today")
        val space = (if (choice?.account != null) context.app.accounts.space(choice.account) else context.app.accounts.current.value.takeIf { choice != null })?.takeIf { it.account.session != null && !it.isEmpty }
        space?.updateToday()
        val state = space?.state?.value ?: return Shown(null, choice, null, emptyList())
        val (content, lines) = linesOf(space.id, state, choice!!.page) ?: return Shown(space, choice, null, emptyList())
        return Shown(space, choice, content, lines)
    }

    fun canPlace(context: Context) = AppWidgetManager.getInstance(context)?.isRequestPinAppWidgetSupported == true
    fun place(context: Context, provider: Class<*>) {
        // Home screens only ask which list it is for when it's added from there. Android fills in the ID of the new widget.
        val choose = if (provider != ListWidget::class.java) null
        else PendingIntent.getActivity(
            context, 0, Intent(context, ChooseActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0,
            // The home screen is what shows then. When this isn't allowed either, tapping the widget asks for a list.
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT >= 34) ActivityOptions.makeBasic().setPendingIntentCreatorBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle() else null,
        )
        AppWidgetManager.getInstance(context).requestPinAppWidget(ComponentName(context, provider), null, choose)
    }

    /** Checks it off, or takes that back when it was [done]. Tapping twice does it once. */
    suspend fun check(context: Context, accountId: String, taskId: String, done: Boolean) {
        val space = context.app.accounts.space(accountId) ?: return
        // The second of two quick taps waits for what the first one does.
        checking.withLock {
            val before = synchronized(checked) { if (done) checked.remove(taskId) else checked[taskId] }
            // It's too late for that when it isn't known anymore.
            if (done) before?.undo?.invoke()
            else if (before == null) {
                space.updateToday()
                val task = space.state.value.task(taskId)?.takeIf { !it.isDone }
                if (task != null) {
                    val undo = Actions(space).complete(listOf(task))
                    synchronized(checked) { checked[taskId] = Checked(accountId, task, undo) }
                }
            }
        }
        synchronized(this) {
            clearing?.cancel()
            clearing = context.app.scope.launch {
                delay(STAYS_MS)
                synchronized(checked) { checked.clear() }
                update(context)
            }
        }
        update(context)
        space.settle()
        SyncWorker.send(context)
    }

    private suspend fun frame(context: Context, id: Int, chosen: Boolean): RemoteViews {
        val shown = shownIn(context, id, chosen)
        val (content, choice) = shown.content to shown.choice
        val colors = Colors(context, (shown.space ?: context.app.accounts.current.value)?.state?.value, content?.tint)
        val left = shown.lines.count { it is Row && !it.done }
        // Not when the account was removed, as another one may be there.
        val signedOut = shown.space == null && (context.app.accounts.current.value == null || (choice != null && (choice.account == null || context.app.accounts.space(choice.account) != null)))
        // Pick one when that wasn't done yet, or when it's gone.
        val page = if (content == null && !signedOut) PendingIntent.getActivity(context, id * 4, Intent(context, ChooseActivity::class.java).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        else open(context, id, shown.space?.id ?: choice?.account, choice?.page ?: "/today")
        return RemoteViews(context.packageName, R.layout.widget_today).apply {
            colors.set(this, R.id.surface, "setColorFilter") { it.background }
            colors.set(this, R.id.name, "setTextColor") { it.text }
            for (view in listOf(R.id.count, R.id.empty)) colors.set(this, view, "setTextColor") { it.muted }
            colors.set(this, R.id.add, "setColorFilter") { it.accent }
            setTextViewText(R.id.name, content?.title ?: if (chosen) "Wobbo" else "Today")
            setTextViewText(R.id.count, if (left > 0) "$left" else "")
            setOnClickPendingIntent(R.id.title, page)
            setOnClickPendingIntent(R.id.empty, page)
            setViewVisibility(R.id.add, if (content == null) View.GONE else View.VISIBLE)
            setOnClickPendingIntent(R.id.add, open(context, id, shown.space?.id, choice?.page ?: "/today", add = true))
            setTextViewText(R.id.empty, content?.empty ?: if (signedOut) "Open Wobbo to sign in" else if (choice == null) "Tap to choose a list" else "This list is gone. Tap to choose another.")
            setEmptyView(R.id.list, R.id.empty)
            // Different for each, or Android mixes them up.
            @Suppress("DEPRECATION")
            setRemoteAdapter(R.id.list, Intent(context, RowService::class.java).setData(Uri.fromParts(if (chosen) "list" else "today", "$id", null)))
            setPendingIntentTemplate(R.id.list, PendingIntent.getActivity(context, 0, Intent(context, TapActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0))
        }
    }

    /** Only to add a task. */
    private fun button(context: Context, id: Int) = RemoteViews(context.packageName, R.layout.widget_add).apply {
        val colors = Colors(context, context.app.accounts.current.value?.state?.value)
        colors.set(this, R.id.surface, "setColorFilter") { it.accent }
        colors.set(this, R.id.add, "setColorFilter") { it.onAccent }
        setOnClickPendingIntent(R.id.surface, open(context, id, null, "/today", add = true))
    }

    /** The numbers tell these apart, as Android only looks at those. */
    private fun open(context: Context, id: Int, account: String?, page: String, add: Boolean = false): PendingIntent =
        PendingIntent.getActivity(context, id * 4 + if (add) 2 else 1, intentFor(context, account, page).putExtra("add", add), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

    fun intentFor(context: Context, account: String?, page: String): Intent =
        Intent(context, MainActivity::class.java).setAction(MainActivity.OPEN).putExtra("account", account).putExtra("page", page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** There are other tasks then. Doesn't wake up the device for it. */
    private fun planTomorrow(context: Context) {
        val intent = PendingIntent.getBroadcast(context, 0, Intent(context, TodayWidget::class.java).setAction(Widget.NEW_DAY), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        context.getSystemService(AlarmManager::class.java).set(AlarmManager.RTC, reminderAt(addDays(com.timvisee.wobbo.core.localDate(), 1), "00:00", 0) + 1000, intent)
    }
}

/** In the look of the app, for the light and dark theme. */
class Colors(context: Context, state: State?, tint: String? = null) {
    private val light: Palette
    private val dark: Palette
    init {
        Device.load(context)
        val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        fun of(dark: Boolean) = palettesFor(context, state?.settings?.look ?: Appearance(), dark, state?.accent ?: "green", Device.colors).page.let { if (tint == null) it else it.tinted(tint) }
        val both = Device.theme == "system" && Build.VERSION.SDK_INT >= 31
        light = of(if (both) false else if (Device.theme == "system") night else Device.theme == "dark")
        this.dark = if (both) of(true) else light
    }

    fun set(views: RemoteViews, view: Int, method: String, color: (Palette) -> String) {
        val (day, night) = listOf(light, dark).map { color(it).toColor().toArgb() }
        // Newer versions change along with the theme by themselves.
        if (Build.VERSION.SDK_INT >= 31) views.setColorInt(view, method, day, night) else views.setInt(view, method, day)
    }
}

abstract class Widget : AppWidgetProvider() {
    override fun onReceive(context: Context, intent: Intent) {
        // Also now and then, for when nothing else tells about changes.
        if (intent.action == NEW_DAY || intent.action == AppWidgetManager.ACTION_APPWIDGET_UPDATE) run(context) { Widgets.update(context) }
        else super.onReceive(context, intent)
    }
    override fun onDeleted(context: Context, ids: IntArray) = Widgets.forget(context, ids)

    companion object {
        const val NEW_DAY = "com.timvisee.wobbo.NEW_DAY"
    }
}
class TodayWidget : Widget()
/** For a list that is chosen when adding it. */
class ListWidget : Widget()
class AddWidget : Widget()

class RowService : RemoteViewsService() {
    override fun onGetViewFactory(intent: Intent) = object : RemoteViewsFactory {
        private val id = intent.data?.schemeSpecificPart?.toIntOrNull() ?: 0
        private val chosen = intent.data?.scheme == "list"
        private var lines = emptyList<Line>()
        private var account = ""
        private var colors: Colors? = null

        override fun onCreate() {}
        override fun onDestroy() {}
        // This is allowed to take a moment.
        override fun onDataSetChanged() = runBlocking {
            val shown = Widgets.shownIn(this@RowService, id, chosen)
            account = shown.space?.id.orEmpty()
            colors = Colors(this@RowService, shown.space?.state?.value, shown.content?.tint)
            // The rest is a tap away.
            lines = if (shown.lines.size <= MAX_LINES) shown.lines else shown.lines.take(MAX_LINES).let { first -> first + Header("${shown.lines.count { it is Row } - first.count { it is Row }} more in the app") }
        }

        override fun getCount() = lines.size
        override fun getViewAt(position: Int): RemoteViews? {
            val colors = colors ?: return null
            return when (val line = lines.getOrNull(position)) {
                is Header -> RemoteViews(packageName, R.layout.widget_header).apply {
                    setTextViewText(R.id.header, line.title)
                    colors.set(this, R.id.header, "setTextColor") { it.muted }
                }
                is Row -> row(line, colors)
                null -> null
            }
        }

        private fun row(row: Row, colors: Colors) = RemoteViews(packageName, R.layout.widget_row).apply {
            val task = row.task
            setImageViewResource(R.id.check, if (row.done) R.drawable.widget_done else R.drawable.widget_circle)
            setContentDescription(R.id.check, if (row.done) "Reopen ${task.name}" else "Complete ${task.name}")
            colors.set(this, R.id.check, "setColorFilter") { palette -> if (row.done) palette.accent else listOf(palette.p1, palette.p2, palette.p3, palette.p4)[(task.priority - 1).coerceIn(0, 3)] }
            setTextViewText(R.id.content, task.name)
            colors.set(this, R.id.content, "setTextColor") { if (row.done) it.muted else it.text }
            setInt(R.id.content, "setPaintFlags", Paint.ANTI_ALIAS_FLAG or if (row.done) Paint.STRIKE_THRU_TEXT_FLAG else 0)
            setTextViewText(R.id.due, row.due)
            setViewVisibility(R.id.due, if (row.due.isEmpty()) View.GONE else View.VISIBLE)
            colors.set(this, R.id.due, "setTextColor") { when (row.urgency) { Urgency.Late -> it.overdue; Urgency.Today -> it.today; Urgency.Later -> it.muted } }
            setTextViewText(R.id.project, row.project)
            colors.set(this, R.id.project, "setTextColor") { it.muted }
            setViewVisibility(R.id.details, if (row.due.isEmpty() && row.project.isEmpty()) View.GONE else View.VISIBLE)
            fun fill(check: Boolean) = Intent().putExtras(Bundle().apply { putString("account", account); putString("task", task.id); putBoolean("check", check); putBoolean("done", row.done) })
            setOnClickFillInIntent(R.id.check, fill(true))
            setOnClickFillInIntent(R.id.row, fill(false))
        }

        override fun getLoadingView(): RemoteViews? = null
        override fun getViewTypeCount() = 2
        override fun getItemId(position: Int) = when (val line = lines.getOrNull(position)) { is Row -> line.task.id; is Header -> "header ${line.title}"; null -> "" }.hashCode().toLong()
        override fun hasStableIds() = true
    }
}

class TapActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val account = intent.getStringExtra("account")
        val task = intent.getStringExtra("task")
        if (account != null && task != null) {
            if (intent.getBooleanExtra("check", false)) app.scope.launch { Widgets.check(applicationContext, account, task, intent.getBooleanExtra("done", false)) }
            else startActivity(Widgets.intentFor(this, account, "/task/$task"))
        }
        finish()
    }
}
