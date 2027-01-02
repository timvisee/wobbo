package com.timvisee.wobbo.data

import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertNotEquals
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.async
import kotlinx.coroutines.CoroutineStart
import android.content.Context
import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.OpenVault
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.core.text
import com.timvisee.wobbo.eventually
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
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
    /** Too long for what is left in the file. */
    private fun Space.addBig(name: String) = Actions(this).addTask(jsonOf("content" to name, "project_id" to "inbox", "description" to "x".repeat(60_000)))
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
    fun `a full device keeps what changes until it's sent`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.isDown = true
        val sql = database.writableDatabase
        val room = sql.maximumSize
        // On the connection that writes, as there are several.
        fun limit(size: Long) {
            sql.beginTransaction()
            try { sql.maximumSize = size } finally { sql.endTransaction() }
        }
        // No more than it has now.
        limit(1)
        val told = async(start = CoroutineStart.UNDISPATCHED) { space.messages.first { "full" in it.text } }
        space.addBig("Bread")
        space.addBig("Butter")
        withTimeout(5000) { told.await() }
        eventually("both wait") { space.connection.value.waiting == 2 }
        assertEquals(3, space.contents().size)
        // There is room again, so that they are stored along with the next one, in order.
        limit(room)
        space.add("Cheese")
        eventually("all are stored") { database.changes("one").let { all -> all.size == 3 && all.all { it.id > 0 } } }
        assertEquals(listOf("Bread", "Butter", "Cheese"), database.changes("one").map { "${(it.body as kotlinx.serialization.json.JsonObject)["content"]}".trim('"').substringBefore(' ') })

        limit(1)
        space.addBig("Jam")
        eventually("it waits") { space.connection.value.waiting == 4 }
        server.isDown = false
        server.received.clear()
        space.synchronize()
        space.waitForSync()
        assertEquals(4, server.changes.count { "$it" == "POST /tasks" })
        assertTrue(database.changes("one").isEmpty())
    }

    @Test
    fun `a change that can't be removed from a full device is sent once`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.isDown = true
        space.add("Bread")
        space.add("Butter")
        space.settle()
        // Neither can telling about one that was refused.
        for ((name, what) in listOf("a" to "DELETE ON changes", "b" to "INSERT ON problems")) {
            database.writableDatabase.execSQL("CREATE TRIGGER $name BEFORE $what BEGIN SELECT RAISE(ABORT, 'full'); END")
        }
        server.isDown = false
        server.received.clear()
        space.synchronize()
        space.synchronize()
        assertEquals(2, server.changes.count { "$it" == "POST /tasks" })
        assertEquals(0, space.connection.value.waiting)

        server.answers = mapOf("POST /tasks" to server.refuse(400, "No"))
        space.add("Jam")
        space.waitForSync()
        eventually("it's told") { space.problems.value.size == 1 }
        assertEquals("Jam", space.problems.value.single().content)
        space.dismiss(space.problems.value.single())
        space.settle()
        assertTrue(database.problems("one").isEmpty())

        // There is room again, so that they all go.
        for (name in listOf("a", "b")) database.writableDatabase.execSQL("DROP TRIGGER $name")
        server.answers = emptyMap()
        space.add("Cheese")
        space.waitForSync()
        database.readableDatabase.rawQuery("SELECT count(*) FROM changes", null).use { it.moveToNext(); assertEquals(0, it.getInt(0)) }
    }

    @Test
    fun `being signed out and removing an account work on a full device`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        for (what in listOf("DELETE ON changes", "DELETE ON accounts", "UPDATE ON accounts")) {
            database.writableDatabase.execSQL("CREATE TRIGGER ${what.replace(" ", "")} BEFORE $what BEGIN SELECT RAISE(ABORT, 'full'); END")
        }
        space.add("Bread")
        space.waitForSync()
        server.answers = mapOf("GET /state" to server.refuse(401, "Sign in"))
        space.synchronize()
        assertEquals(null, space.account.session)
        assertTrue(space.isEmpty)
        space.signOut()
    }

    @Test
    fun `a server that got HTTPS keeps the account and its changes`(): Unit = runBlocking {
        val accounts = (context as TestApp).accounts
        val data = Api(server.address) { "secret" }.get("/state", com.timvisee.wobbo.core.Data.serializer())
        val before = accounts.add(SignedIn("http://todo.example.com", "secret", data))
        before.add("Bread")
        before.settle()
        val after = accounts.add(SignedIn("https://todo.example.com", "new", data))
        assertEquals(before.id, after.id)
        assertEquals("https://todo.example.com", after.account.server)
        assertEquals("https://todo.example.com", after.api.server)
        assertEquals(1, accounts.all.value!!.count { it.server.endsWith("todo.example.com") })
        assertEquals(1, after.connection.value.waiting)
        // Never back to one without.
        assertNotEquals(after.id, accounts.add(SignedIn("http://todo.example.com", "secret", data)).id)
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

    @Test
    fun `a deleted project waits until that can't be undone anymore`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        val project = space.state.value.data.projects.first()
        val before = space.contents()
        val messages = java.util.concurrent.CopyOnWriteArrayList<Message>()
        val listening = launch(Dispatchers.Default) { space.messages.collect(messages::add) }
        eventually("it listens") { space.messages.subscriptionCount.value > 0 }
        Actions(space).deleteWithUndo(project)
        assertEquals(null, space.state.value.project(project.id))
        eventually("it says so") { messages.isNotEmpty() }
        space.synchronize()
        assertTrue(server.changes.isEmpty())
        messages.single().undo!!()
        // Such as when the time is over, or something else is asked from the server.
        space.release()
        eventually("it is back") { space.state.value.project(project.id) != null && space.connection.value.waiting == 0 }
        assertEquals(before, space.contents())
        assertTrue(server.changes.isEmpty() && database.changes("one").isEmpty())

        Actions(space).deleteWithUndo(project)
        eventually("it says so again") { messages.size == 2 }
        messages[1].gone()
        eventually("it is sent") { server.changes.any { "$it" == "DELETE /projects/${project.id}" } }
        listening.cancel()
    }

    @Test
    fun `a new password keeps this device signed in`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.answers = mapOf("POST /me/password" to server.answer(204, "", "set-cookie" to "session=fresh; HttpOnly; Path=/"))
        space.request("POST", "/me/password", jsonOf("password" to "lamp tulip orbit"))
        assertEquals("session=fresh", server.received.last { it.path == "/state" }.cookie)
        assertEquals("fresh", database.accounts().single().session)
        assertEquals(0, signedOut)
    }

    @Test
    fun `the old session ends before the new one arrives`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        val late = server.answer(204, "", "set-cookie" to "session=fresh; HttpOnly; Path=/").newBuilder().headersDelay(700, java.util.concurrent.TimeUnit.MILLISECONDS).build()
        server.answers = mapOf("POST /me/password" to late)
        val asking = launch(Dispatchers.Default) { space.request("POST", "/me/password", jsonOf("password" to "lamp tulip orbit")) }
        eventually("it is asked") { server.changes.isNotEmpty() }
        server.answers = mapOf("POST /me/password" to late, "GET /state" to server.refuse(401, "Please sign in"))
        space.synchronize()
        server.answers = mapOf("POST /me/password" to late)
        asking.join()
        assertEquals("fresh", database.accounts().single().session)
        assertEquals(0, signedOut)
        assertEquals(listOf("Milk"), space.contents())
    }

    @Test
    fun `asking goes on after a change in between`(): Unit = runBlocking {
        val space = open()
        space.synchronize()
        server.meanwhile = { if (it == "GET /state") { server.meanwhile = {}; space.add("Bread") } }
        server.answers = mapOf("POST /me/demo/code" to server.answer(200, """{"code": "K7PM-2XQ9"}"""))
        assertNotEquals(null, space.request("POST", "/me/demo/code"))
        // In the order that they were made.
        assertEquals(listOf("POST /tasks", "POST /me/demo/code"), server.changes.map { "$it" })
    }
}
