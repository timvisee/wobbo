package com.timvisee.wobbo.widget

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.R
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.Data
import com.timvisee.wobbo.core.Project
import com.timvisee.wobbo.core.Section
import com.timvisee.wobbo.core.Task
import com.timvisee.wobbo.core.User
import com.timvisee.wobbo.core.addDays
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.core.localDate
import com.timvisee.wobbo.data.SignedIn
import com.timvisee.wobbo.eventually
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [26, 35])
class WidgetsTest {
    private val app get() = RuntimeEnvironment.getApplication() as TestApp
    private val server = FakeServer()
    private val today = localDate()

    @After
    fun tearDown() = server.close()

    private suspend fun signIn(vararg tasks: Task, projects: List<Project> = emptyList(), sections: List<Section> = emptyList()): String {
        val user = User("anna", "Anna", settings = jsonOf("time_format" to "24"))
        val data = Data(user = user, projects = listOf(Project("inbox", name = "Inbox", isInbox = true)) + projects, sections = sections, tasks = tasks.toList())
        server.state = com.timvisee.wobbo.core.json.encodeToString(Data.serializer(), data)
        return app.accounts.add(SignedIn(server.address, "session", data)).id
    }
    private suspend fun rows() = Widgets.shownIn(app, 0, false).lines.filterIsInstance<Row>()
    private suspend fun names() = rows().map { (if (it.done) "x " else "") + it.task.content }

    @Test
    fun `shows what the page of today has, with what is late first`(): Unit = runBlocking {
        signIn(
            Task("1", "inbox", content = "At half past", dueDate = today, dueTime = "17:30"), Task("2", "inbox", content = "Late", dueDate = addDays(today, -1)), Task("3", "inbox", content = "Tomorrow", dueDate = addDays(today, 1)),
            Task("4", "inbox", content = "Someday"), Task("5", "inbox", content = "Hidden", dueDate = today, waitUntil = addDays(today, 2)),
        )
        val rows = rows()
        assertEquals(listOf("Late", "At half past"), rows.map { it.task.content })
        assertEquals(listOf("Yesterday", "17:30"), rows.map { it.due })
        assertEquals(listOf(Urgency.Late, Urgency.Today), rows.map { it.urgency })
    }

    @Test
    fun `shows a list that was chosen, by section or by day`(): Unit = runBlocking {
        val home = Project("home", name = "Home", look = com.timvisee.wobbo.core.Look(emoji = "🏡", tint = "blue"))
        val account = signIn(
            Task("1", "home", content = "Bins"), Task("2", "home", content = "Oven", sectionId = "kitchen", dueDate = today), Task("3", "home", content = "Rack", parentId = "2"),
            Task("4", "inbox", content = "Mail", dueDate = addDays(today, 1), labels = listOf("desk")), projects = listOf(home), sections = listOf(Section("kitchen", "home", "Kitchen"), Section("hall", "home", "Hall")),
        )
        suspend fun lines(page: String): List<String>? {
            Widgets.choose(app, 7, Choice(account, page))
            val shown = Widgets.shownIn(app, 7, true)
            return shown.content?.let { content -> listOf(content.title) + shown.lines.map { if (it is Row) listOf(it.task.content, it.due, it.project).filter(String::isNotEmpty).joinToString(", ") else "# ${(it as Header).title}" } }
        }
        assertEquals(listOf("🏡 Home", "Bins", "# Kitchen", "Oven, Today"), lines("/project/home"))
        assertEquals(listOf("Upcoming", "# Today", "Oven, Home", "# Tomorrow", "Mail, Inbox"), lines("/upcoming"))
        assertEquals(listOf("Inbox", "Mail, Tomorrow"), lines("/inbox"))
        assertEquals(listOf("@desk", "Mail, Tomorrow, Inbox"), lines("/label/desk"))
        // Deleted since, or chosen for an account that was removed.
        assertEquals(null, lines("/project/gone"))
        Widgets.forget(app, intArrayOf(7))
        assertEquals(null, Widgets.shownIn(app, 7, true).choice)
    }

    @Test
    fun `checks off, and takes that back`(): Unit = runBlocking {
        val account = signIn(Task("1", "inbox", content = "One", dueDate = today), Task("2", "inbox", content = "Two", dueDate = today))
        Widgets.check(app, account, "1", false)
        // Tapped again before it showed.
        Widgets.check(app, account, "1", false)
        // Stays at its place, so that the next one doesn't move.
        assertEquals(listOf("x One", "Two"), names())
        eventually("it's sent") { server.changes.any { it.path == "/tasks/1/complete" } }
        // Not in the widget of someone else.
        val other = server.state
        val second = app.accounts.add(SignedIn(server.address, "other", Data(user = User("ben", "Ben"), projects = listOf(Project("bens", name = "Inbox", isInbox = true)))))
        server.state = other
        Widgets.choose(app, 8, Choice(second.id, "/today"))
        assertEquals(0, Widgets.shownIn(app, 8, true).lines.size)
        app.accounts.open(account)
        Widgets.check(app, account, "1", true)
        assertEquals(listOf("One", "Two"), names())
        eventually("that is sent too") { server.changes.any { it.path == "/tasks/1/reopen" } }
    }

    @Test
    fun `can be drawn, also without an account`(): Unit = runBlocking {
        val manager = AppWidgetManager.getInstance(app)
        val id = shadowOf(manager).createWidget(TodayWidget::class.java, R.layout.widget_today)
        Widgets.update(app, intArrayOf(id))
        fun text(view: Int) = shadowOf(manager).getViewFor(id).findViewById<TextView>(view).text.toString()
        assertEquals("Open Wobbo to sign in", text(R.id.empty))
        signIn(Task("1", "inbox", content = "One", dueDate = today))
        Widgets.update(app, intArrayOf(id))
        assertEquals("1", text(R.id.count))
        val factory = RowService().apply { attach(app) }.onGetViewFactory(Intent().setData(android.net.Uri.fromParts("today", "$id", null)))
        factory.onDataSetChanged()
        assertEquals(1, factory.count)
        val row = factory.getViewAt(0).apply(app, FrameLayout(app))
        assertEquals("One", row.findViewById<TextView>(R.id.content).text.toString())
        assertEquals(View.GONE, row.findViewById<View>(R.id.due).visibility)
    }
}

private fun RowService.attach(app: android.content.Context) {
    val method = android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", android.content.Context::class.java)
    method.isAccessible = true
    method.invoke(this, app)
}
