package com.timvisee.wobbo.notify

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.Data
import com.timvisee.wobbo.core.Formatting
import com.timvisee.wobbo.core.Notice
import com.timvisee.wobbo.core.Task
import com.timvisee.wobbo.core.User
import com.timvisee.wobbo.core.addDays
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.core.localDate
import com.timvisee.wobbo.core.reminderAt
import com.timvisee.wobbo.data.SignedIn
import com.timvisee.wobbo.data.State
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [35])
class NotifierTest {
    private val app get() = RuntimeEnvironment.getApplication() as TestApp
    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private val shown get() = manager.activeNotifications.map { it.notification.extras.getString(Notification.EXTRA_TITLE) }
    private val server = FakeServer()

    /** Far from midnight, whenever this runs. */
    private val today = localDate()
    private val noon = reminderAt(today, "12:00", 0)
    private val minute = 60_000L

    private fun task(id: String, time: String? = "12:00", date: String? = today, change: Task.() -> Task = { this }) =
        Task(id, projectId = "inbox", content = id, createdBy = "anna", dueDate = date, dueTime = time).change()
    private fun state(vararg tasks: Task, settings: Array<Pair<String, Any?>> = emptyArray()) =
        State(Data(user = User("anna", settings = jsonOf(*settings)), tasks = tasks.toList()), today)

    @Before
    fun setUp() {
        Formatting.locale = Locale.UK
        Formatting.hour12 = false
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
    }

    @After
    fun tearDown() = server.close()

    @Test
    fun `reminds of what is due and mine`() {
        val state = state(
            task("Bins"), task("Done") { copy(completedAt = 1) }, task("Of Sam") { copy(assigneeId = "sam") }, task("All day", null), task("Later", "13:00"),
        )
        assertEquals(listOf("Bins"), remindersBetween(state, noon - minute, noon, false).map { it.task?.id })
        val early = state(task("Bins"), settings = arrayOf("notify_before" to 30))
        assertEquals(listOf(noon - 30 * minute), remindersBetween(early, noon - 60 * minute, noon, false).map { it.at })
        assertTrue(remindersBetween(state(task("Bins"), settings = arrayOf("notify_due" to false)), 0, noon, false).isEmpty())
    }

    @Test
    fun `the day starts with an overview`() {
        val state = state(task("Bins"), task("Old", null, addDays(today, -2)), settings = arrayOf("notify_overview" to true, "notify_overview_at" to "08:00"))
        val eight = reminderAt(today, "08:00", 0)
        assertEquals(listOf(eight), remindersBetween(state, eight - minute, eight, true).map { it.at })
        // The server does it when that can reach us.
        assertTrue(remindersBetween(state, eight - minute, eight, false).isEmpty())
        assertEquals("1 task today, 1 overdue", overview(state)?.title)
        assertNull(overview(state()))
    }

    @Test
    fun `only tells about new notices that someone wants`() {
        val items = listOf(Notice("5", "comment"), Notice("4", "due"), Notice("3", "assigned", readAt = 1), Notice("2", "assigned"), Notice("1", "assigned"))
        assertEquals(listOf("5", "2"), newNotices(items, "1", assigned = true, comments = true).map { it.id })
        assertEquals(listOf("5"), newNotices(items, "1", assigned = false, comments = true).map { it.id })
        // There is no setting for these.
        val problems = listOf(Notice("3", "problem"), Notice("2", "sync"))
        assertEquals(listOf("3", "2"), newNotices(problems, "1", assigned = false, comments = false).map { it.id })
    }

    private fun signIn(vararg tasks: Task): String = runBlocking {
        val data = state(*tasks).data
        // It asks the server for the state too.
        server.state = com.timvisee.wobbo.core.json.encodeToString(Data.serializer(), data)
        app.accounts.add(SignedIn(server.address, "secret", data)).id.also { app.notifier.setOn(it, true) }
    }

    @Test
    fun `reminds once, and plans the next`(): Unit = runBlocking {
        val account = signIn(task("Bins"), task("Oven", "12:30"))
        app.notifier.remind(noon - minute)
        assertTrue(shown.isEmpty())
        app.notifier.remind(noon)
        assertEquals(listOf("Bins"), shown)
        val alarms = shadowOf(app.getSystemService(AlarmManager::class.java)).scheduledAlarms
        assertEquals(listOf(noon + 30 * minute), alarms.map { it.triggerAtMs })
        // Later the server says it too, or the device restarts.
        manager.cancelAll()
        app.notifier.receive(account, Push("Bins", task = "Bins", due = "${today}T12:00"))
        app.notifier.remind(noon + minute)
        assertTrue(shown.isEmpty())
        app.notifier.remind(noon + 30 * minute)
        assertEquals(listOf("Oven"), shown)
    }

    @Test
    fun `catches up after the device was off`(): Unit = runBlocking {
        signIn(task("Bins"))
        app.notifier.remind(noon - 60 * minute)
        app.notifier.remind(noon + 60 * minute)
        assertEquals(listOf("Bins"), shown)
    }

    @Test
    fun `signing out hides what was shown`(): Unit = runBlocking {
        val account = signIn(task("Bins"))
        app.notifier.remind(noon - minute)
        app.notifier.remind(noon)
        app.accounts.remove(app.accounts.space(account)!!)
        assertTrue(shown.isEmpty())
    }

    @Test
    fun `nothing for who turned it off`(): Unit = runBlocking {
        val account = signIn(task("Bins"))
        app.notifier.setOn(account, false)
        app.notifier.remind(noon - minute)
        app.notifier.remind(noon)
        assertTrue(shown.isEmpty())
    }
}
