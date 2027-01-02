package com.timvisee.wobbo.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.util.Locale

// Cases from the tests of the website, for what was made again here.

private const val TODAY = "2026-01-07" // A Wednesday.
private var last = 0
private fun task(id: String, change: Task.() -> Task = { this }) = Task(id, projectId = "own", content = id, createdBy = "me", position = (++last).toDouble()).change()

class CoreTest {
    @Before
    fun setUp() {
        Formatting.locale = Locale.UK
        Formatting.hour12 = false
    }

    @Test
    fun `rules go on`() {
        assertEquals("FREQ=MONTHLY;BYMONTHDAY=31", ruleAfter("FREQ=MONTHLY", "2027-01-31", "2027-02-28"))
        assertEquals("FREQ=YEARLY;BYMONTHDAY=29", ruleAfter("FREQ=YEARLY", "2024-02-29", "2025-02-28"))
        assertEquals("FREQ=MONTHLY", ruleAfter("FREQ=MONTHLY", "2027-01-28", "2027-02-28"))
        assertEquals("FREQ=MONTHLY;FROM=DONE", ruleAfter("FREQ=MONTHLY;FROM=DONE", "2027-01-31", "2027-02-28"))
    }

    @Test
    fun `descriptions can be parsed back`() {
        for (rule in listOf(
            "FREQ=DAILY", "FREQ=DAILY;INTERVAL=3;FROM=DONE", "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", "FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=31",
            "FREQ=MONTHLY;BYMONTHDAY=-1", "FREQ=DAILY;INTERVAL=3;FLEX=1", "FREQ=WEEKLY;FLEX=1", "FREQ=YEARLY;FLEX=1",
        )) assertEquals(rule, parse(describeRule(rule), quickAddContext).recurrence)
    }

    @Test
    fun `says what stopped working`() {
        val sync = Notice("1", "sync", name = "Inbox", body = "The key isn’t accepted anymore")
        assertEquals("Syncing needs your attention", titleOf(sync))
        assertEquals("The key isn’t accepted anymore", describeNotice(sync, TODAY))
        val backup = Notice("2", "problem", name = "Inbox", body = "The last backup failed\nThe disk is full.")
        assertEquals("The last backup failed", titleOf(backup))
        assertEquals("The disk is full.", describeNotice(backup, TODAY))
        assertEquals("Bins", titleOf(Notice("3", "due", name = "Bins")))
    }

    @Test
    fun `leaves ordinary text alone`() {
        for (text in listOf("Read chapter 5", "Email bob@example.com about C#", "Ask #nobody about p5", "Todayish monkeys may march", "Watch https://example.com/#home", "Buy 2 apples at Lidl", "every 0 days")) {
            val parsed = parse(text, quickAddContext)
            assertEquals(text, parsed.content)
            assertEquals(emptyList<Match>(), parsed.matches)
        }
    }

    @Test
    fun `dismissing a word falls back to the one before`() {
        val text = "Call today every friday tomorrow at 9 today 17:00"
        val ignored = mutableListOf<Span>()
        val steps = mutableListOf<String>()
        while (true) {
            val matches = parse(text, quickAddContext.copy(ignored = ignored)).matches
            if (matches.isEmpty()) break
            steps += matches.joinToString(", ") { it.text }
            ignored += matches.last().let { Span(it.start, it.end) }
        }
        assertEquals(listOf("every friday, today, 17:00", "every friday, at 9, today", "every friday, tomorrow, at 9", "every friday, tomorrow", "today, every friday", "today"), steps)
    }

    @Test
    fun `keeps ignoring words while typing`() {
        /** The caret is at `|`, and the ignored words are between brackets. */
        fun read(marked: String): Triple<String, List<Span>, Int> {
            val spans = mutableListOf<Span>()
            val text = StringBuilder()
            var caret = 0
            for (char in marked) when (char) {
                '[' -> spans += Span(text.length, 0)
                ']' -> spans[spans.lastIndex] = spans.last().copy(end = text.length)
                '|' -> caret = text.length
                else -> text.append(char)
            }
            return Triple(text.toString(), spans, caret)
        }
        for ((from, to) in listOf(
            "Plan [friday] party" to "Plan the| [friday] party", "Plan [friday] party" to "Plan [friday] party tomorrow|", "Plan [friday] party" to "Plan| party",
            "Plan [friday] party" to "Plan [fri|day] party", "Plan [friay] party" to "Plan [frid|ay] party", "Plan [frida]" to "Plan [friday|]", "Plan [friday]" to "Plan [friday] |",
            "Plan [friday] party" to "Call tomorrow|", "[today]" to "[today] today|", "[today]" to "today| [today]", "today [today]" to "|[today]",
        )) {
            val (before, ignored) = read(from)
            val (after, expected, caret) = read(to)
            assertEquals("$from to $to", expected, moveIgnored(ignored, before, after, caret))
        }
    }

    @Test
    fun `a project to change a template`() {
        val project = json.decodeFromString(Project.serializer(), """{"id":"p","name":"Trip (template)","editing":{"template":"t","day":"2026-07-01","given":{"a":{"day":2,"due_date":"2026-07-03"}}}}""")
        assertEquals(Editing("t", "2026-07-01", mapOf("a" to Given(2, null, emptyList(), "2026-07-03"))), project.editing)
        // It's not something to do, also when that was started on another device.
        val task = Task("a", "p", content = "Pack")
        assertEquals(emptyList<Task>(), com.timvisee.wobbo.data.State(Data(projects = listOf(project), tasks = listOf(task)), "2026-07-01").open)
        assertEquals(listOf(task), com.timvisee.wobbo.data.State(Data(projects = listOf(project.copy(editing = null)), tasks = listOf(task)), "2026-07-01").open)
    }

    @Test
    fun `editing a task`() {
        val friday = Schedule("2026-01-09", "09:00")
        val weekly = friday.copy(recurrence = "FREQ=WEEKLY;BYDAY=FR")
        fun edit(current: Schedule, text: String) = reschedule(current, parse(text, Context(TODAY, "08:00")), TODAY)
        assertEquals(Schedule(TODAY, null, "FREQ=DAILY"), edit(Schedule(), "x every day"))
        assertEquals(friday.copy(recurrence = "FREQ=DAILY"), edit(friday, "x every day"))
        assertEquals(Schedule("2026-01-12", "09:00", "FREQ=WEEKLY;BYDAY=MO"), edit(friday, "x every monday"))
        assertEquals(friday.copy(recurrence = "FREQ=MONTHLY;BYMONTHDAY=9"), edit(friday, "x every month"))
        assertEquals(Schedule("2026-01-15", "09:00", "FREQ=MONTHLY;BYMONTHDAY=15"), edit(friday, "x every 15th"))
        assertEquals(Schedule("2027-01-05", "09:00", "FREQ=YEARLY"), edit(friday, "x every 5 jan"))
        assertEquals(friday.copy(recurrence = "FREQ=YEARLY;INTERVAL=2"), edit(friday, "x every 2 years"))
        assertEquals(friday.copy(dueTime = "17:00"), edit(friday, "x at 17:00"))
        assertEquals(weekly.copy(dueDate = "2026-01-08"), edit(weekly, "x tomorrow"))
        assertEquals(weekly, edit(weekly, "x p1"))
        assertEquals(Schedule(TODAY, "09:00", "FREQ=DAILY"), edit(friday.copy(dueDate = "2026-01-02"), "x every day"))
        val text = "Plan friday party tomorrow p1"
        assertEquals(emptyList<Match>(), parse(text, Context(TODAY, ignored = recognized(text, Context(TODAY)))).matches)
    }

    @Test
    fun chores() {
        val today = "2026-01-20"
        fun flex(due: String, rule: String = "FREQ=WEEKLY;INTERVAL=2") = Schedule(due, null, "$rule;FLEX=1")
        for ((due, phase) in listOf("2026-02-03" to Phase.Early, "2026-01-25" to Phase.Early, "2026-01-24" to Phase.Good, "2026-01-16" to Phase.Good, "2026-01-15" to Phase.Late)) {
            assertEquals(due, phase, ripeness(flex(due), today)!!.phase)
        }
        assertNull(ripeness(Schedule("2026-01-19", null, "FREQ=DAILY"), today))
        assertEquals("FREQ=MONTHLY;INTERVAL=2;FLEX=1", flexibleRule("FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=5;FROM=DONE"))
        assertNull(flexibleRule("FREQ=WEEKLY;BYDAY=MO,TH"))
        assertEquals(listOf("today", "yesterday", "4 weeks ago", "3 months ago", "3 years ago"), listOf("2026-01-20", "2026-01-19", "2025-12-20", "2025-10-20", "2023-01-20").map { agoInDays(it, today) })
        val members = listOf("a", "b", "c").map { Member(it, it) }
        val task = task("x") { copy(turns = listOf("c", "a", "gone"), recurrence = "FREQ=DAILY", assigneeId = "c") }
        assertEquals("a", nextTurn(task, members)!!.id)
        assertEquals("c", nextTurn(task.copy(assigneeId = "a"), members)!!.id)
        assertEquals("c", nextTurn(task.copy(assigneeId = "b"), members)!!.id)
        assertNull(nextTurn(task.copy(recurrence = null), members))
        val all = listOf(Member("a", "a"), Member("d", "d", disabled = true), Member("e", "e"))
        assertEquals("e", nextTurn(task.copy(turns = listOf("a", "d", "e"), assigneeId = "d"), all)!!.id)
    }

    @Test
    fun waiting() {
        val name = { id: String -> if (id == "a") "Buy paint" else null }
        assertEquals("until Friday", formatWait("2026-01-09", null, TODAY, name = name))
        assertEquals("until tomorrow and until “Buy paint” is done", formatWait("2026-01-08", "a", TODAY, name = name))
        assertEquals("until a task in another project is done", formatWait(null, "hidden", TODAY, true) { null })
        assertEquals("", formatWait(TODAY, "gone", TODAY, name = name))
        assertEquals("2028-04-01", movedAlong("2027-04-01", "2027-04-30", "2028-04-30"))
        assertNull(movedAlong("2027-05-01", "2027-04-30", "2027-05-30"))
        val tasks = listOf(
            task("top"), task("child") { copy(parentId = "top") }, task("grandchild") { copy(parentId = "child") }, task("after") { copy(waitsFor = "child") }, task("later") { copy(waitsFor = "after") },
            task("free"), task("done") { copy(completedAt = 1) }, task("elsewhere") { copy(projectId = "q") },
        )
        fun ids(id: String) = waitCandidates(tasks, tasks.first { it.id == id }).joinToString(",") { it.id }
        assertEquals("free,elsewhere", ids("child"))
        assertEquals("free,elsewhere", ids("top"))
        assertEquals("top,child,grandchild,after,later,elsewhere", ids("free"))
    }

    @Test
    fun planning() {
        fun plan(vararg tasks: Task) = toPlan(tasks.toList(), TODAY, "me", setOf("own")).map { "${it.reason.name.lowercase()} ${it.task.content}" }
        assertEquals(
            listOf("overdue later", "overdue late", "today noon", "today any time", "soon thursday", "important urgent"),
            plan(
                task("someday"), task("urgent") { copy(priority = 1) }, task("thursday") { copy(dueDate = "2026-01-08") }, task("next week") { copy(dueDate = "2026-01-14") },
                task("noon") { copy(dueDate = TODAY, dueTime = "12:00") }, task("any time") { copy(dueDate = TODAY) }, task("late") { copy(dueDate = "2026-01-02") }, task("later") { copy(dueDate = "2025-12-31") },
            ),
        )
        assertEquals(
            listOf("today mine", "today daily today"),
            plan(
                task("mine") { copy(dueDate = TODAY, projectId = "shared", assigneeId = "me") }, task("theirs") { copy(dueDate = TODAY, assigneeId = "other") }, task("nobody") { copy(dueDate = TODAY, projectId = "shared") },
                task("daily") { copy(dueDate = "2026-01-08", recurrence = "FREQ=DAILY") }, task("daily today") { copy(dueDate = TODAY, recurrence = "FREQ=DAILY") },
            ),
        )
        fun times(count: Int, back: Int) = List(count) { addDays(TODAY, -back) }
        assertNull(usualPace(times(4, 1) + times(9, 5), TODAY))
        assertEquals(Pace(4, "on a Wednesday"), usualPace(times(3, 7) + times(4, 14) + times(30, 21) + times(3, 28) + times(9, 0), TODAY))
        assertEquals(Pace(2, "a day"), usualPace(listOf(1, 2, 5, 6, 8, 15).flatMap { times(2, it) }, TODAY))
        assertEquals("Nothing planned yet. You usually finish about 5 a day.", describeDay(0, 0, Pace(5, "a day")).text)
        val tasks = listOf(task("a"), task("b"), task("c"), task("9") { copy(dueTime = "09:00") }, task("17") { copy(dueTime = "17:00") })
        assertEquals(listOf("9", "c", "17", "a", "b"), arrange(tasks, listOf("17", "c", "9", "a", "b")).map { it.id })
        assertEquals(listOf("c", "a", "b", "9", "17"), arrange(tasks, listOf("c")).map { it.id })
    }

    @Test
    fun views() {
        val view = complete(Page.Project, jsonOf("sort" to "name", "waiting" to true))
        assertEquals(jsonOf("sort" to "name", "waiting" to true), changesOf(Page.Project, view))
        assertEquals(Page.Today.usual, complete(Page.Today, jsonOf("sort" to "manual", "group" to "nonsense")))
        val tasks = listOf(
            task("late") { copy(dueDate = "2026-01-01", priority = 1) }, task("now") { copy(dueDate = TODAY, labels = listOf("b", "a")) }, task("soon") { copy(dueDate = "2026-01-14", assigneeId = "anna") },
            task("far") { copy(dueDate = "2026-01-15", labels = listOf("a")) }, task("never"),
        )
        val people = listOf(Member("anna", "Anna"), Member("ben", "Ben"))
        val projects = listOf(Project("own", name = "Home"), Project("q", name = "Work"))
        for ((by, expected) in listOf(
            GroupBy.None to ":late+now+soon+far+never", GroupBy.Date to "Overdue:late Today:now Next 7 days:soon Later:far No date:never", GroupBy.Priority to "Urgent:late No priority:now+soon+far+never",
            GroupBy.Person to "Anna:soon Nobody:late+now+far+never", GroupBy.Label to "@a:now+far @b:now No label:late+soon+never", GroupBy.Project to "Home:late+now+soon+far+never",
        )) assertEquals(expected, groupTasks(tasks, by, TODAY, people, projects).joinToString(" ") { group -> "${group.title}:${group.tasks.joinToString("+") { it.id }}" })
        assertEquals(listOf("Today", "Tomorrow", "No date"), groupTasks(emptyList(), GroupBy.Date, TODAY, people, projects, true).map { it.title })
        assertEquals(listOf("Step 2", "step 10", "Über"), listOf("step 10", "Über", "Step 2").sortedWith(natural))
    }

    @Test
    fun text() {
        assertTrue(startsWords(fold("Café (terrace)"), wordsOf("CAFE terr")))
        assertFalse(startsWords(fold("Café"), wordsOf("afe")))
        val text = "Before\n- [ ] one\n  - [x] two\n3) three\nafter"
        val items = blocksOf(text).filterIsInstance<Block.Item>()
        assertEquals(listOf(false, true, null), items.map { it.done })
        assertEquals(listOf(0, 1, 0), items.map { it.depth })
        assertEquals("Before\n- [x] one\n  - [x] two\n3) three\nafter", toggleBox(text, 1))
        assertEquals(0 to "\n- [ ] ", continueList("x\n- [x] one"))
        assertEquals(0 to "\n10. ", continueList("9. nine"))
        assertEquals(2 to "", continueList("- one\n- "))
        assertNull(continueList("plain"))
        assertEquals(listOf(4..22), linksIn("See https://example.com."))
    }

    @Test fun `links in a template go to the new tasks`() {
        fun link(id: String) = "[x](https://a.example/today?task=$id)"
        val tasks = listOf(Task("a", "own", content = "Do ${link("b")}", description = "${link("b")} ${link("z")}", position = 1.0), Task("b", "own", content = "B", position = 2.0))
        val data = snapshot(Project("own", name = "Trip", color = "blue"), emptyList(), tasks, "2026-01-01")
        assertEquals(listOf(null, "b"), data.tasks.map { it.was })
        var id = 0
        val made = expand(data, "2026-01-01", "p", emptyList(), emptyList()) { "id${++id}" }
        assertEquals("Do ${link("id2")}", made[0]["content"].text)
        assertEquals("${link("id2")} ${link("z")}", made[0]["description"].text)
    }

    @Test
    fun templates() {
        val day = "2026-02-01"
        val tasks = listOf(
            task("a") { copy(dueDate = "2026-01-30", sectionId = "s", labels = listOf("x")) }, task("b") { copy(parentId = "a", priority = 1) }, task("c") { copy(waitsFor = "a", waitUntil = "2026-01-31") },
        )
        val data = snapshot(Project("own", name = "Trip", color = "blue"), listOf(Section("s", "own", "First")), tasks, day)
        assertEquals(TemplateTask("a", day = -2, section = 0, labels = listOf("x")), data.tasks[0])
        assertEquals(0, data.tasks[1].parent)
        assertEquals(0, data.tasks[2].after)
        assertFalse("priority" in json.encodeToString(TemplateData.serializer(), data.copy(tasks = data.tasks.take(1))))
        var id = 0
        val inputs = expand(data, "2026-03-01", "p", listOf("new"), emptyList()) { "id${++id}" }
        assertEquals("2026-02-27", inputs[0]["due_date"].text)
        assertEquals("new", inputs[0]["section_id"].text)
        assertEquals("id1", inputs[1]["parent_id"].text)
        assertEquals("id1", inputs[2]["waits_for"].text)
        assertEquals("2026-01-12", fit("FREQ=WEEKLY;BYDAY=MO", TODAY))
        assertEquals("2 weeks before", describeDays(-14))
    }

    @Test
    fun reminders() {
        val zone = java.time.ZoneId.of("Europe/Amsterdam")
        fun at(text: String) = java.time.LocalDateTime.parse(text).atZone(zone).toInstant().toEpochMilli()
        assertEquals(at("2026-01-07T08:30"), reminderAt(TODAY, "09:00", 30, zone))
        // The clocks change on the 29th. An hour is an hour, but a day before is at the same time.
        assertEquals(at("2026-03-28T09:00"), reminderAt("2026-03-29", "09:00", 1440, zone))
        assertEquals("Tomorrow at 09:00", describeDue("2026-01-08", "09:00", TODAY))
    }

    @Test
    fun `colors can be read`() {
        for (dark in listOf(false, true)) for (accent in ACCENTS.keys) for (look in PRESETS.values + Appearance()) {
            val all = palettes(look, dark, accent)
            for (palette in listOfNotNull(all.page, all.side, all.tasks, all.page.tinted("yellow"))) {
                assertTrue("$look $accent $dark", contrast(palette.text, palette.background) >= 4.5)
                assertTrue("$look $accent $dark", contrast(palette.muted, palette.background) >= 4.4)
                assertTrue("$look $accent $dark", contrast(palette.onAccent, palette.fill) >= 4.5)
            }
        }
        assertEquals("#ffffff", palettes(Appearance(), false, "green").page.background)
    }

    @Test
    fun `reads what the server sends`() {
        val data = json.decodeFromString(Data.serializer(), """{"user":{"id":"u","settings":{"week_start":6,"goal":"many","new":1}},"projects":[{"id":"p","name":"P","is_inbox":true,"view":{"sort":"name"}}],"tasks":[{"id":"t","project_id":"p","content":"x","due_date":"2026-01-01","something":[]}]}""")
        assertTrue(data.projects[0].isInbox)
        assertEquals("2026-01-01", data.tasks[0].dueDate)
        assertEquals(6, settingsOf(data.user).weekStart)
        assertEquals(5, settingsOf(data.user).goal)
        val task = data.tasks[0].with(jsonOf("due_date" to null, "labels" to listOf("a"), "priority" to 2))
        assertNull(task.dueDate)
        assertEquals(listOf("a"), task.labels)
        assertEquals("x", task.content)
    }

    @Test
    fun activity() {
        val entry = json.decodeFromString(Entry.serializer(), """{"id":"1","project_id":"p","task_id":"t","kind":"changed","at":1,"changes":{"due":{"from":{"due_date":null},"to":{"due_date":"2026-01-08","due_time":"09:00"}},"priority":{"from":4,"to":1},"section":{"from":"a","to":null}}}""")
        assertEquals("scheduled it for tomorrow 09:00, set its priority to urgent and moved it out of its section", describe(entry, TODAY, "me") { null })
        val added = List(5) { Entry("$it", "p", "t$it", Actor("me", "Me"), at = 100L - it, kind = "added") }
        assertEquals(listOf("added 5 tasks"), grouped(added, TODAY, "me") { null }.map { it.text })
    }

    @Test
    fun namesWithLettersThatAreTwoInLowerCase() {
        val context = quickAddContext.copy(projects = listOf(Project("work", name = "İş")))
        for (text in listOf("Bel #İş", "Bel #İş now", "Bel #iş")) {
            val parsed = parse(text, context)
            assertEquals("work", parsed.projectId)
            assertEquals(3, parsed.matches.single().text.length)
        }
    }

    @Test
    fun repeatsWithoutName() {
        assertEquals("FREQ=WEEKLY", parseDate("weekly", Context(TODAY)).recurrence)
        assertEquals("09:00", parseDate("Daily at 9", Context(TODAY)).dueTime)
        assertEquals(null, parse("weekly", Context(TODAY)).recurrence)
    }

    @Test
    fun `tasks that are not on screen keep their place`() {
        fun task(id: String, position: Int, section: String? = null) = Task(id, projectId = "p", sectionId = section, content = id, position = position.toDouble())
        val tasks = listOf(task("c", 43), task("a", 41), task("hidden", 42), task("first", 40), task("elsewhere", 42, "s"))
        assertEquals(listOf("first", "c", "a", "hidden"), withHidden(listOf("c", "a"), tasks))
        val moved = listOf(task("moved", 1), task("left", 2), task("x", 3, "s"), task("waits", 4, "s"), task("y", 5, "s"))
        assertEquals(listOf("moved", "x", "waits", "y"), withHidden(listOf("moved", "x", "y"), moved, "moved", "s"))
    }

    @Test
    fun `sends only what a look has`() {
        assertEquals("""{"look":{"header":"hills","emoji":"x"}}""", jsonOf("look" to Look(header = "hills", emoji = "x")).toString())
    }

    @Test
    fun tellsWhatMergingDoes() {
        assertEquals("Your project then goes to the archive, so nothing is lost.", describeMerge(Merged(), "Anna"))
        assertEquals(
            "3 tasks and 1 comment that are only in yours will move there, where everyone in it can see them. 1 task is in both. Where these differ, the one of Anna stays. Your project then goes to the archive, so nothing is lost.",
            describeMerge(Merged(moved = 3, same = 1, comments = 1), "Anna"),
        )
    }

    private val withTasks = quickAddContext.copy(projectId = "own", tasks = { listOf(
        task("paint") { copy(content = "Buy paint") }, task("more") { copy(content = "Buy paint on friday") }, task("far") { copy(content = "Call Sam", projectId = "home") },
    ) })
    private fun refs(text: String, context: Context = withTasks) = parse(text, context).let { listOf(it.content, it.waitsFor, it.refs.joinToString(",") { task -> task.id }) }

    @Test
    fun `waits for another task`() {
        assertEquals(listOf("Paint the wall", "paint", ""), refs("Paint the wall wait until &Buy paint"))
        assertEquals(listOf("Paint", "more", ""), refs("Paint wait until &buy paint on friday"))
        assertEquals(listOf("Paint", "far", ""), refs("Paint wait until &Call Sam"))
        assertEquals(listOf("Paint wait until Buy paint", null, "paint"), refs("Paint wait until &Buy paint", withTasks.copy(canWait = { false })))
        assertEquals(listOf("Paint wait until Buy paint", null, "paint"), refs("Paint wait until &Buy paint", withTasks.copy(waiting = false)))
    }

    @Test
    fun `a name goes to the field and back`() {
        val server = "https://todo.example.com"
        val paint = task("paint") { copy(content = "Buy **blue** paint") }
        val twin = task("twin") { copy(content = "Buy blue paint") }
        val old = linkTo(server, paint.copy(content = "Buy paint"))
        val link = linkTo(server, paint)
        fun again(content: String, more: String = ""): Pair<String, String> {
            val (text, refs) = toTyped(content, { url -> url.substringAfter("$server/today?task=", "").ifEmpty { null } }) { if (it == "paint") paint else null }
            val context = withTasks.copy(tasks = { listOf(twin) }, refs = refs, link = { linkTo(server, it) })
            return text to parse(text + more, context.copy(ignored = recognized(text, context))).content
        }
        assertEquals("Ask Sam about &Buy blue paint, or not" to "Ask Sam about $link, or not", again("Ask Sam about $old, or not"))
        assertEquals("&Buy blue paint" to link, again(old, " tomorrow"))
        assertEquals("**Wait** until &Buy blue paint" to "**Wait** until $link", again("**Wait** until $old"))
        val gone = linkTo(server, task("gone") { copy(content = "Sand walls") })
        assertEquals("&Sand walls and &Buy blue paint" to "$gone and $link", again("$gone and $old"))
        for (text in listOf("See [this](https://elsewhere.example/today?task=x)", "($link)", "Salt & pepper")) assertEquals(text to text, again(text))
        assertEquals("Ask about Buy blue paint", task("a") { copy(content = "*Ask* about $link") }.name)
    }

    @Test
    fun `mentions other tasks`() {
        assertEquals(listOf("Ask Bo about buy paint", null, "paint"), refs("Ask Bo about &buy paint today"))
        assertEquals(listOf("Call Sam, then Buy paint and call sam", null, "far,paint"), refs("&Call Sam, then &Buy paint and &call sam"))
        for (text in listOf("Salt & pepper", "R&D", "Ask about &nothing", "&", "a & Buy paint")) assertEquals(listOf(text, null, ""), refs(text))
        val paint = task("paint") { copy(content = "Buy \\*paint\\* [red]") }
        val link = """[Buy \*paint\* (red)](https://todo.example.com/today?task=paint)"""
        assertEquals(link, linkTo("https://todo.example.com/", paint))
        assertEquals("Buy *paint* (red)", plainOf(link))
    }

    @Test
    fun `a project can have an own look`() {
        val project = Project("home", name = "Home", look = Look(tint = "pink"))
        val own = project.withOwnLook(Look(tint = "blue"))
        assertEquals(listOf("blue", "pink"), listOf(own.look?.tint, own.lookForAll?.tint))
        assertEquals("pink", own.withOwnLook(null).lookForAll?.tint)
        assertEquals(project, own.withoutOwnLook())
        assertEquals(Project("home", name = "Home"), own.withSharedLook(null))
    }

    @Test
    fun `a project can have an own name`() {
        val project = Project("home", name = "Home", color = "red")
        val own = project.changed(jsonOf("own_name" to "House"))
        assertEquals(listOf("House", "Home", "red"), listOf(own.name, own.nameForAll, own.color))
        val renamed = own.changed(jsonOf("name" to "Our home", "color" to "blue"))
        assertEquals(listOf("House", "Our home", "blue"), listOf(renamed.name, renamed.nameForAll, renamed.color))
        assertEquals("Our home", renamed.changed(jsonOf("own_name" to null)).name)
    }
}
