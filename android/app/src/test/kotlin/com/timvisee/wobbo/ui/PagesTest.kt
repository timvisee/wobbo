package com.timvisee.wobbo.ui

import com.timvisee.wobbo.core.Project
import com.timvisee.wobbo.core.User
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import android.content.Intent
import android.net.Uri
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.click
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.test.core.app.ActivityScenario
import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.MainActivity
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.Data
import com.timvisee.wobbo.core.addDays
import com.timvisee.wobbo.core.json
import com.timvisee.wobbo.core.localDate
import com.timvisee.wobbo.core.text
import com.timvisee.wobbo.data.SignedIn
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.eventually
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [35], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PagesTest {
    @get:Rule
    val compose = createEmptyComposeRule()
    private val app get() = RuntimeEnvironment.getApplication() as TestApp
    private val today = localDate()
    private lateinit var server: FakeServer
    private lateinit var space: Space
    private lateinit var scenario: ActivityScenario<MainActivity>

    @Before
    fun setUp() {
        server = FakeServer()
        server.state = """{
            "user": {"id": "anna", "name": "Anna", "email": "anna@example.com", "is_admin": true},
            "projects": [
                {"id": "inbox", "name": "Inbox", "is_inbox": true, "owner_id": "anna"},
                {"id": "home", "name": "Home", "owner_id": "anna", "look": {"emoji": "🏡", "scene": "garden"}},
                {"id": "trip", "name": "Trip", "owner_id": "sam", "layout": "board", "favorite": true},
                {"id": "work", "name": "Work", "owner_id": "anna", "position": 9}
            ],
            "sections": [{"id": "kitchen", "project_id": "home", "name": "Kitchen"}, {"id": "ideas", "project_id": "trip", "name": "Ideas"}],
            "members": {"trip": [{"id": "anna", "name": "Anna"}, {"id": "sam", "name": "Sam"}]},
            "labels": [{"name": "errand", "color": "red"}],
            "tasks": [
                {"id": "bins", "project_id": "home", "content": "Take out the bins", "description": "https://example.com/bins", "due_date": "$today", "due_time": "19:30", "recurrence": "FREQ=WEEKLY", "priority": 1, "labels": ["errand"]},
                {"id": "stove", "project_id": "home", "section_id": "kitchen", "content": "Fix the stove", "description": "- [ ] Buy parts\n- [x] Look at it", "due_date": "${addDays(today, -2)}", "comment_count": 1},
                {"id": "parts", "project_id": "home", "section_id": "kitchen", "parent_id": "stove", "content": "Buy parts"},
                {"id": "pan", "project_id": "home", "section_id": "kitchen", "content": "Scrub the pan", "position": 9},
                {"id": "oven", "project_id": "home", "content": "Clean the oven", "description": "https://example.com/oven", "waits_for": "stove"},
                {"id": "hike", "project_id": "trip", "section_id": "ideas", "content": "Hike to the glacier", "assignee_id": "anna", "due_date": "${addDays(today, 3)}"}
            ]
        }"""
        server.answers = mapOf(
            "GET /tasks/stove/comments" to server.answer(200, """[{"id": "c", "user_id": "sam", "user_name": "Sam", "content": "Again?", "created_at": 1}]"""),
        )
        space = runBlocking { app.accounts.add(SignedIn(server.address, "secret", json.decodeFromString(Data.serializer(), server.state))) }
    }

    @After
    fun tearDown() {
        if (::scenario.isInitialized) scenario.close()
        server.close()
    }

    private fun open(page: String) {
        val intent = Intent(app, MainActivity::class.java).setAction(MainActivity.OPEN).putExtra("account", space.id).putExtra("page", page)
        if (::scenario.isInitialized) scenario.onActivity { it.startActivity(intent); shadowStart(it, intent) } else scenario = ActivityScenario.launch(intent)
        compose.waitForIdle()
    }

    /** Like the system does when it is open already. */
    private fun shadowStart(activity: MainActivity, intent: Intent) = org.robolectric.util.ReflectionHelpers.callInstanceMethod<Unit>(activity, "onNewIntent", org.robolectric.util.ReflectionHelpers.ClassParameter.from(Intent::class.java, intent))

    @Test
    fun `a demo account tells when it ends`() {
        server.state = server.state.replace("\"is_admin\": true", "\"demo_until\": ${System.currentTimeMillis() + 23 * 3_600_000 + 1_800_000}")
        space = runBlocking { app.accounts.add(SignedIn(server.address, "secret", json.decodeFromString(Data.serializer(), server.state))) }
        server.answers += mapOf("POST /me/demo/code" to server.answer(200, """{"code": "K7PM-2XQ9", "expires_at": 1}"""))
        open("/browse")
        compose.waitUntil(5000) { compose.onAllNodesWithText("Demo · 23 hours left").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Demo · 23 hours left").performClick()
        compose.onNodeWithText("Delete now…").assertExists()
        open("/settings/account")
        compose.waitUntil(5000) { compose.onAllNodesWithText("Show a code").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Show a code").performSemanticsAction(SemanticsActions.OnClick)
        // Syncs before and after asking for it, which takes a while on a busy computer.
        compose.waitUntil(20_000) { compose.onAllNodesWithText("K7PM-2XQ9").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun `every page opens`() {
        for ((page, text) in listOf(
            "/today" to "Take out the bins", "/upcoming" to "Hike to the glacier", "/search" to "Search", "/browse" to "Trip", "/inbox" to "Inbox",
            "/project/home" to "Kitchen", "/project/trip" to "Ideas", "/project/gone" to "", "/task/stove" to "Buy parts", "/task/hike" to "Hike to the glacier", "/task/gone" to "",
            "/label/errand" to "Take out the bins", "/assigned" to "Hike to the glacier", "/waiting" to "Clean the oven", "/completed" to "Completed", "/trash" to "Trash", "/activity" to "Activity",
            "/statistics" to "Statistics", "/notices" to "Notifications", "/plan" to "", "/settings" to "Settings",
        ) + SETTINGS.map { it.path to it.title }) {
            open(page)
            if (text.isNotEmpty()) try {
                compose.waitUntil(5000) { compose.onAllNodesWithText(text, substring = true).fetchSemanticsNodes().isNotEmpty() }
            } catch (error: androidx.compose.ui.test.ComposeTimeoutException) {
                throw AssertionError("$page doesn't show $text")
            }
        }
    }

    @Test
    fun `puts tasks and projects in order without dragging`() {
        fun move(text: String, name: String) {
            compose.waitUntil(5000) { compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }
            val actions = compose.onNodeWithText(text).fetchSemanticsNode().config[SemanticsActions.CustomActions]
            val action = actions.find { it.label == name } ?: throw AssertionError("$text has only ${actions.map { it.label }}")
            compose.runOnIdle { action.action() }
        }
        open("/project/home")
        move("Scrub the pan", "Move up")
        eventually("the tasks are sent") { server.changes.any { "$it" == "POST /tasks/reorder" } }
        assertEquals("""["pan","stove"]""", "${server.changes.single { "$it" == "POST /tasks/reorder" }.json["ids"]}")
        open("/browse")
        move("Home", "Move down")
        eventually("the projects are sent") { server.changes.any { "$it" == "POST /projects/reorder" } }
        assertEquals("""["work","home"]""", "${server.changes.single { "$it" == "POST /projects/reorder" }.json["ids"]}")
    }

    @Test
    fun `adds what is typed`() {
        open("/today")
        compose.onNodeWithContentDescription("Add task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Water plants every Sunday", substring = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("Task name").performTextInput("Buy paint tomorrow p2 #home")
        compose.onNodeWithText("Add").performClick()
        eventually("it is sent") { server.changes.any { "$it" == "POST /tasks" } }
        val sent = server.changes.single { "$it" == "POST /tasks" }.json
        assertEquals(listOf("Buy paint", addDays(today, 1), "home", "2"), listOf("content", "due_date", "project_id", "priority").map { sent[it].text ?: "${sent[it]}" })
    }

    @Test
    fun `the keyboard adds a task with the choices on screen`() {
        open("/project/home")
        compose.onNodeWithContentDescription("Add task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithTag("Task name").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("Task name").performTextInput("Buy paint")
        compose.onNodeWithContentDescription("Priority: Priority").performClick()
        waitFor("High")
        compose.onNodeWithText("High").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithContentDescription("Priority: High").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("Task name").performImeAction()
        eventually("it is sent") { server.changes.any { "$it" == "POST /tasks" } }
        val sent = server.changes.single { "$it" == "POST /tasks" }.json
        assertEquals(listOf("Buy paint", "2"), listOf("content", "priority").map { sent[it].text ?: "${sent[it]}" })
    }

    @Test
    fun `choices in an open sheet add up`() {
        open("/project/home")
        compose.onNodeWithContentDescription("View").performClick()
        waitFor("Show waiting tasks")
        // Or it answers with the view from before.
        server.close()
        compose.onNodeWithText("Show waiting tasks").performClick()
        compose.onNodeWithText("Show completed tasks").performClick()
        // Only asked while those are shown, so the sheet knows.
        waitFor("In their section")
        val view = space.state.value.let { it.viewOf(com.timvisee.wobbo.core.Page.Project, it.project("home")) }
        assertEquals(true to true, view.waiting to view.completed)
    }

    @Test
    fun `waits for a task that is picked`() {
        open("/project/home")
        compose.onNodeWithContentDescription("Add task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithTag("Task name").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("Task name").performTextInput("Cook dinner wait until ")
        waitFor("Pick a date…")
        compose.onNodeWithText("Next week").assertExists()
        compose.onNodeWithTag("Task name").performTextInput("stov")
        waitFor("&Fix the stove")
        compose.onNodeWithText("&Fix the stove").performClick()
        compose.onNodeWithText("Add").performClick()
        eventually("it is sent") { server.changes.any { "$it" == "POST /tasks" } }
        val sent = server.changes.single { "$it" == "POST /tasks" }.json
        assertEquals(listOf("Cook dinner", "stove", null), listOf(sent["content"].text, sent["waits_for"].text, sent["due_date"].text))
    }

    @Test
    fun `mentions another task in the name`() {
        open("/project/home")
        compose.onNodeWithContentDescription("Add task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithTag("Task name").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("Task name").performTextInput("Ask about &hik")
        waitFor("&Hike to the glacier")
        compose.onNodeWithText("&Hike to the glacier").performClick()
        compose.onNodeWithText("Add").performClick()
        eventually("it is sent") { server.changes.any { "$it" == "POST /tasks" } }
        val sent = server.changes.single { "$it" == "POST /tasks" }.json
        assertEquals("Ask about [Hike to the glacier](${server.address.trimEnd('/')}/today?task=hike)", sent["content"].text)
        assertEquals("", sent["description"].text)
    }

    @Test
    fun `completes a task`() {
        open("/project/home")
        // It repeats, so it's back next week. Not after loading what this server has, which never changes.
        server.answers += "GET /state" to server.refuse(500, "Not now")
        compose.onNodeWithContentDescription("Complete Take out the bins").performClick()
        eventually("it is sent") {
            compose.mainClock.advanceTimeBy(100)
            server.changes.any { "$it" == "POST /tasks/bins/complete" }
        }
        assertTrue(space.state.value.task("bins")!!.dueDate!! > today)
    }

    @Test
    fun `a task slides back when it is not rescheduled`() {
        open("/project/home")
        val name = compose.onNodeWithText("Take out the bins")
        fun place() = name.getUnclippedBoundsInRoot().left
        val before = place()
        // As fast as a finger is, and slowly.
        for (step in listOf(16L, 100L)) {
            name.performTouchInput { swipe(center, center.copy(x = center.x - 500f), step * 10) }
            compose.waitUntil(5000) { compose.onAllNodesWithText("Tomorrow").fetchSemanticsNodes().isNotEmpty() }
            assertEquals(before, place())
            compose.onNodeWithContentDescription("Close sheet").performSemanticsAction(SemanticsActions.OnClick)
            compose.waitUntil(5000) { compose.onAllNodesWithContentDescription("Close sheet").fetchSemanticsNodes().isEmpty() }
            assertEquals(before, place())
        }
        assertTrue(server.changes.isEmpty())
    }

    /** It can have the focus and a text without any height. */
    private fun assertFieldShows() = compose.onNode(isFocused()).fetchSemanticsNode().size.let { assertTrue("$it", it.height > 15) }

    @Test
    fun `a task without a description can get one`() {
        open("/task/parts")
        waitFor("Add subtask")
        compose.onNodeWithContentDescription("Description").performClick()
        compose.waitUntil(5000) { compose.onAllNodes(isFocused()).fetchSemanticsNodes().isNotEmpty() }
        assertFieldShows()
    }

    @Test
    fun `asking for the description goes on typing there`() {
        open("/today")
        compose.onNodeWithContentDescription("Add task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Description").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Description").performClick()
        compose.waitUntil(5000) { compose.onAllNodes(isFocused() and hasTestTag("Description")).fetchSemanticsNodes().isNotEmpty() }
        assertFieldShows()
    }

    @Test
    fun `merges a project that is here twice`() {
        server.state = server.state.trim().removeSuffix("}") + """, "doubles": [{"project_id": "home", "other_id": "trip", "name": "Trip", "owner": "Sam"}]}"""
        server.answers += "POST /me/doubles" to server.answer(200, """{"moved": 2, "same": 1, "left": 0, "comments": 0}""")
        runBlocking { space.synchronize() }
        open("/project/home")
        waitFor("You have this project twice")
        compose.onNodeWithText("Merge…").performClick()
        waitFor("2 tasks that are only in yours will move there")
        assertTrue("preview" in server.changes.last().body)
        compose.onNodeWithText("Merge projects").performClick()
        eventually("it is merged") {
            compose.mainClock.advanceTimeBy(100)
            server.changes.count { "$it" == "POST /me/doubles" } == 2
        }
        assertTrue("preview" !in server.changes.last().body)
    }

    @Test
    fun `a description that is only a link can be changed`() {
        open("/task/oven")
        waitFor("example.com/oven")
        compose.onNodeWithContentDescription("Edit description").performClick()
        compose.waitUntil(5000) { compose.onAllNodes(isFocused()).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(isFocused()).performTextInput(" too")
        waitFor("https://example.com/oven too")
        assertFieldShows()
    }

    @Test
    fun `tapping the name of a task opens it, and not the link below`() {
        open("/project/home")
        waitFor("example.com/bins")
        compose.onNodeWithText("Take out the bins", useUnmergedTree = true).performTouchInput { click(center.copy(y = bottom - 2)) }
        waitFor("Add subtask")
    }

    @Test
    fun `tapping a description goes on typing there`() {
        open("/task/stove")
        waitFor("Look at it")
        compose.onNodeWithText("Look at it").performClick()
        compose.waitUntil(5000) { compose.onAllNodes(isFocused() and hasTestTag("Description")).fetchSemanticsNodes().isNotEmpty() }
        assertFieldShows()
    }

    @Test
    fun `holding a card on a board selects it, without opening it`() {
        open("/project/trip")
        waitFor("Hike to the glacier")
        compose.onNodeWithText("Hike to the glacier").performTouchInput { longClick(durationMillis = 1000) }
        compose.waitUntil(5000) { compose.onAllNodesWithContentDescription("1 selected").fetchSemanticsNodes().isNotEmpty() }
        assertTrue(compose.onAllNodesWithContentDescription("Task actions").fetchSemanticsNodes().isEmpty())
    }

    /** What the face at the top says from pulling down until it's gone. */
    private fun pullDown(on: String = "Kitchen"): List<String> {
        val said = mutableListOf<String>()
        // Or this waits until all animations are done.
        compose.mainClock.autoAdvance = false
        compose.onNodeWithText(on).performTouchInput { swipe(center, center.copy(y = center.y + 900f), 300) }
        val until = System.currentTimeMillis() + 4000
        while (System.currentTimeMillis() < until) {
            compose.mainClock.advanceTimeByFrame()
            val now = listOf("Refreshing", "Up to date").find { compose.onAllNodesWithContentDescription(it).fetchSemanticsNodes().isNotEmpty() }
            if (now == null && said.isNotEmpty()) break
            if (now != null && said.lastOrNull() != now) said += now
            Thread.sleep(10)
        }
        compose.mainClock.autoAdvance = true
        return said
    }

    @Test
    fun `pulling down looks for changes`() {
        open("/project/home")
        waitFor("Kitchen")
        server.state = server.state.replace("Take out the bins", "Take out the paper")
        assertTrue(compose.onAllNodesWithText("Take out the paper").fetchSemanticsNodes().isEmpty())
        // It may be too fast to see that it's busy.
        assertEquals("Up to date", pullDown().last())
        waitFor("Take out the paper")
        // It doesn't say so when that didn't work.
        server.close()
        assertTrue("Up to date" !in pullDown())
    }

    @Test
    fun `the appearance has a preview that can be folded`() {
        fun shows() = compose.onAllNodesWithTag("preview").fetchSemanticsNodes().isNotEmpty()
        open("/settings/appearance")
        waitFor("Preview")
        assertTrue(shows())
        compose.onNodeWithText("Preview").performClick()
        compose.waitUntil(5000) { !shows() }
        // The next time too.
        open("/settings")
        waitFor("Reminders")
        open("/settings/appearance")
        waitFor("Preview")
        assertTrue(!shows())
        compose.onNodeWithText("Preview").performClick()
        compose.waitUntil(5000) { shows() }
    }

    @Test
    fun `completes a task while planning`() {
        open("/plan")
        waitFor("Fix the stove")
        // Loading what this server has would bring it back.
        server.answers += "GET /state" to server.refuse(500, "Not now")
        compose.onNodeWithContentDescription("Complete Fix the stove").performClick()
        // After showing it as done for a moment.
        compose.waitUntil(8000) { server.changes.any { "$it" == "POST /tasks/stove/complete" } }
        compose.waitUntil(5000) { compose.onAllNodesWithText("Fix the stove").fetchSemanticsNodes().isEmpty() }
        waitFor("Take out the bins")
    }

    @Test
    fun `holding browse switches to another account`() {
        open("/today")
        waitFor("Take out the bins")
        // Just the one account.
        compose.onNodeWithText("Browse").performTouchInput { longClick() }
        compose.waitForIdle()
        assertTrue(compose.onAllNodesWithText("Switch account").fetchSemanticsNodes().isEmpty())
        val ben = Data(user = User("ben", "Ben", "ben@example.com"), projects = listOf(Project("bens", name = "Inbox", isInbox = true)))
        val other = runBlocking { app.accounts.add(SignedIn("http://other.example.com", "other", ben)) }
        open("/today")
        waitFor("Take out the bins")
        compose.onNodeWithText("Browse").performTouchInput { longClick() }
        waitFor("Switch account")
        compose.onNodeWithText("ben@example.com", substring = true).performClick()
        compose.waitUntil(5000) { app.accounts.current.value?.id == other.id }
    }

    @Test
    fun `settings have nothing to refresh`() {
        open("/settings")
        waitFor("Appearance")
        assertEquals(emptyList<String>(), pullDown("Appearance"))
    }

    private fun start(intent: Intent) {
        scenario = ActivityScenario.launch(intent.setClass(app, MainActivity::class.java))
        compose.waitForIdle()
    }
    private fun waitFor(text: String) = compose.waitUntil(8000) { compose.onAllNodesWithText(text, substring = true).fetchSemanticsNodes().isNotEmpty() }
    private fun link(server: String, page: String, user: String = "anna") =
        Intent(Intent.ACTION_VIEW, Uri.Builder().scheme("com.timvisee.wobbo").path("/open").appendQueryParameter("server", server).appendQueryParameter("page", page).appendQueryParameter("user", user).build())
    private fun share(text: String) = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)

    @Test
    fun `opens a link from the website`() {
        start(link(server.address, "/project/home"))
        waitFor("Kitchen")
    }

    @Test
    fun `asks before going to an unknown server`() = FakeServer().use { other ->
        start(link(other.address, "/project/home"))
        waitFor("You opened a link to a server")
        compose.onNodeWithText(other.address).assertExists()
        assertTrue(other.received.isEmpty())
        // Such as from a notification, which is about an account that is there.
        open("/project/home")
        waitFor("Kitchen")
    }

    @Test
    fun `opens the address of a page that is shared`() {
        start(share("Fix the stove ${server.address}/today?task=stove"))
        waitFor("Buy parts")
    }

    @Test
    fun `recognizes another server when sharing a page of it`() = FakeServer().use { other ->
        start(share("${other.address}/project/abc"))
        waitFor("You opened a link to a server")
    }

    @Test
    fun `adds anything else that is shared as a task`() = FakeServer().use { other ->
        other.answers = mapOf("GET /auth" to other.answer(404))
        start(share("Nice recipe ${other.address}/project/soup"))
        waitFor("Nice recipe")
        compose.onNodeWithText("Add").assertExists()
        Unit
    }

    @Test
    fun `a list that is shared becomes separate tasks`() {
        start(share("- Milk\n- Bread tomorrow\n\n- Eggs"))
        waitFor("These are 3 separate tasks")
        compose.onNodeWithText("Add 3 tasks").performClick()
        eventually("they are sent") { server.changes.count { "$it".startsWith("POST /tasks") } > 0 }
        assertTrue(linesIn("Nice recipe\nhttps://example.com/pie").isEmpty())
        assertTrue(linesIn("Just one").isEmpty())
    }

    @Test
    fun `the title of a list that is shared is not a task`() {
        start(share("- Tea\n- Cake").putExtra(Intent.EXTRA_SUBJECT, "Groceries"))
        waitFor("These are 2 separate tasks")
        compose.onNodeWithText("•  Tea").assertExists()
        Unit
    }

    @Test
    fun `goes on with the next task in the list, and adds one above`() {
        open("/project/home")
        // Loading what this server has would take the new one away.
        server.answers += "GET /state" to server.refuse(500, "Not now")
        compose.onNodeWithText("Take out the bins").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithContentDescription("Next task").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithContentDescription("Next task").performClick()
        waitFor("Buy parts")
        compose.onNodeWithContentDescription("Previous task").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Take out the bins").fetchSemanticsNodes().isNotEmpty() }

        val actions = com.timvisee.wobbo.data.Actions(space)
        val id = actions.addTask(com.timvisee.wobbo.core.jsonOf("content" to "First", "project_id" to "home"))
        actions.placeBefore(listOf(id), "bins")
        val order = space.state.value.data.tasks.filter { it.projectId == "home" && it.sectionId == null }.sortedBy { it.position }.map { it.content }
        assertTrue("$order", order.indexOf("First") == order.indexOf("Take out the bins") - 1)
    }
}
