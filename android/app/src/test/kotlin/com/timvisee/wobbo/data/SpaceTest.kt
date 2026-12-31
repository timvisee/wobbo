package com.timvisee.wobbo.data

import android.content.Context
import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.OpenVault
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.core.text
import com.timvisee.wobbo.eventually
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
import org.robolectric.annotation.Config

/** Changes have to survive no connection, a closed app and a server that says no. */
@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [35])
class SpaceTest {
    private val context: Context get() = RuntimeEnvironment.getApplication()
    private lateinit var server: FakeServer
    private lateinit var database: Database
    private val opened = mutableListOf<Space>()
    private var signedOut = 0

    @Before
    fun setUp() {
        // The app opens the same database when it starts.
        runBlocking { (context as TestApp).accounts.start() }
        server = FakeServer()
        database = Database(context, OpenVault)
        database.save(Account("one", server.address, "anna", "Anna", "anna@example.com", "secret"))
    }

    @After
    fun tearDown() {
        opened.forEach { it.close() }
        database.close()
        server.close()
    }

    /** What the app does when it starts. */
    private fun open() = Space(database.accounts().single(), database, Files(context, "one"), { signedOut++ }).also { opened += it }
    private fun Space.contents() = state.value.data.tasks.filter { it.completedAt == null }.map { it.content }.sorted()
    private fun Space.add(name: String) = Actions(this).addTask(jsonOf("content" to name, "project_id" to "inbox"))
    private fun Space.waitForSync() = eventually("everything is sent") { connection.value.waiting == 0 && connection.value.online }

    @Test
    fun `changes without a connection survive closing the app`(): Unit = runBlocking {
        val before = open()
        before.synchronize()
        assertEquals(listOf("Milk"), before.contents())
        server.isDown = true
        before.add("Bread")
        Actions(before).complete(listOf(before.state.value.task("milk")!!))
        assertEquals(listOf("Bread"), before.contents())
        eventually("it notices") { !before.connection.value.online }
        before.settle()
        before.close()

        val after = open()
        assertEquals(listOf("Bread"), after.contents())
        assertEquals(2, after.connection.value.waiting)
        server.isDown = false
        server.received.clear()
        after.synchronize()
        after.waitForSync()
        assertEquals(listOf("POST /tasks", "POST /tasks/milk/complete"), server.changes.map { "$it" })
        // For whom, as someone else could be signed in by now.
        assertTrue(server.changes.all { it.user == "anna" && it.cookie == "session=secret" })
        assertTrue(database.changes("one").isEmpty())
    }

    @Test
    fun `closing right after a change does not lose it`(): Unit = runBlocking {
        val before = open()
        before.synchronize()
        before.save()
        server.isDown = true
        before.add("Bread")
        // Only the change itself is stored by then, not what it did.
        eventually("it is stored") { database.changes("one").isNotEmpty() }
        before.close()
        assertEquals(listOf("Bread", "Milk"), open().contents())
    }

    @Test
    fun `what the server refuses is not lost silently`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.answers = mapOf("PATCH /tasks/milk" to server.refuse(400, "That name is too long"))
        Actions(space).update(space.state.value.task("milk")!!, jsonOf("content" to "Oat milk"))
        space.add("Bread")
        space.waitForSync()
        val problem = space.problems.value.single()
        assertTrue(problem.text, "That name is too long" in problem.text)
        assertEquals("Oat milk", problem.content)
        // The rest goes on, and the server is right about the name.
        assertTrue(server.changes.any { "$it" == "POST /tasks" })
        eventually("the name is back") { space.contents() == listOf("Milk") }
    }

    @Test
    fun `nothing disappears while others are sent`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        // All at different moments of sending the ones before.
        repeat(60) {
            space.add("Task $it")
            Thread.sleep(it % 7L)
            // Loads what the server has, which never includes these.
            if (space.connection.value.waiting == 0) assertTrue("Task $it", server.changes.size == it + 1)
        }
        space.waitForSync()
        assertEquals((0 until 60).map { "Task $it" }, server.changes.map { it.json["content"].text })
    }

    @Test
    fun `a failing server gets it again`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.answers = mapOf("POST /tasks" to server.refuse(500, "Something went wrong"))
        space.add("Bread")
        eventually("it is stuck") { space.connection.value.stuck != null }
        assertEquals(1, database.changes("one").size)
        server.answers = emptyMap()
        space.synchronize()
        assertNull(space.connection.value.stuck)
        assertTrue(database.changes("one").isEmpty() && space.problems.value.isEmpty())
    }

    @Test
    fun `a task without its section still arrives`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.answers = mapOf("POST /tasks" to server.refuse(404, "Not found"))
        Actions(space).addTask(jsonOf("content" to "Bread", "project_id" to "inbox", "section_id" to "gone"))
        space.waitForSync()
        val attempts = server.changes.filter { "$it" == "POST /tasks" }.map { it.json }
        assertEquals("gone", attempts[0]["section_id"].text)
        assertTrue(attempts.size > 1 && "section_id" !in attempts[1])
        assertEquals(1, space.problems.value.size)
    }

    @Test
    fun `changes wait for signing in again`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        val expired = server.refuse(401, "Please sign in")
        server.answers = mapOf("POST /tasks" to expired, "GET /state" to expired)
        space.add("Bread")
        eventually("the session ended") { signedOut > 0 }
        // Nothing to see for who doesn't sign in.
        assertTrue(space.isEmpty)
        assertNull(database.accounts().single().session)
        assertEquals(1, database.changes("one").size)
        server.answers = emptyMap()
        server.received.clear()
        val data = Api(server.address) { "new" }.get("/state", com.timvisee.wobbo.core.Data.serializer())
        space.signedIn(space.account.copy(session = "new"), data)
        assertEquals(listOf("Bread", "Milk"), space.contents())
        eventually("it is sent") { server.changes.any { "$it" == "POST /tasks" && it.cookie == "session=new" } }
    }
}
