package com.timvisee.wobbo.core

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** What the server and the website are tested with too. */
class SharedCasesTest {
    private fun cases(name: String) = (json.parseToJsonElement(File(System.getProperty("cases"), name).readText()) as JsonArray).map { it as JsonArray }

    @Test
    fun recurrence() {
        val cases = cases("recurrence.json")
        assertTrue(cases.size > 20)
        for ((rule, due, today, expected) in cases) assertEquals("$rule from $due on $today", expected.text, nextOccurrence(rule.text!!, due.text!!, today.text!!))
    }

    @Test
    fun `quick add`() {
        val cases = cases("quickadd.json")
        assertTrue(cases.size > 50)
        val wrong = cases.mapNotNull { (text, expected) ->
            val parsed = parse(text.text!!, quickAddContext)
            val actual: Map<String, JsonElement> = with(parsed) {
                jsonOf(
                    "content" to content, "due_date" to dueDate, "due_time" to dueTime, "recurrence" to recurrence, "wait_until" to waitUntil, "priority" to priority,
                    "project_id" to projectId, "section_id" to sectionId, "assignee_id" to assigneeId, "labels" to labels.ifEmpty { null },
                ).filterValues { it != kotlinx.serialization.json.JsonNull }
            }
            if (JsonObject(actual) == expected) null else "${text.text}\n  expected $expected\n  but got  ${JsonObject(actual)}"
        }
        assertEquals("${wrong.size} of ${cases.size}:\n${wrong.take(20).joinToString("\n")}", 0, wrong.size)
    }
}

val quickAddContext = Context(
    today = "2026-01-07", // A Wednesday.
    now = "12:00",
    projectId = "inbox",
    projects = listOf(Project("home", name = "Home"), Project("garden", name = "Home garden")),
    sections = listOf(Section("doing", "home", "In progress")),
    people = { if (it == "home") listOf(Member("anna", "Anna Smith", "a@example.com")) else emptyList() },
)
