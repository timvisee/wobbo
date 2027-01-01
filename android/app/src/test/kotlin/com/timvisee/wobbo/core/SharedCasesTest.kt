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

    @Test
    fun markdown() {
        fun inline(parts: List<Inline>): String = parts.joinToString("") { part ->
            when (part) {
                is Inline.Text -> part.text
                is Inline.Code -> "<code>${part.text}</code>"
                is Inline.Bold -> "<b>${inline(part.parts)}</b>"
                is Inline.Italic -> "<i>${inline(part.parts)}</i>"
                is Inline.Struck -> "<s>${inline(part.parts)}</s>"
                is Inline.Link -> "<a ${part.url}>${part.parts?.let(::inline) ?: part.url}</a>"
            }
        }
        fun show(text: String) = inline(inlineOf(text))
        for ((text, expected) in cases("markdown.json")) {
            val actual = blocksOf(text.text!!).joinToString("") { block ->
                when (block) {
                    is Block.Text -> show(block.text)
                    is Block.Quote -> "<quote>${show(block.text)}</quote>"
                    is Block.Heading -> "<h${block.level}>${show(block.text)}</h${block.level}>"
                    is Block.Item -> "<li>${show(block.text)}</li>"
                    is Block.Code -> "<pre>${block.text}</pre>"
                    is Block.Rule -> "<hr>"
                }
            }
            assertEquals(text.text, expected.text, actual)
        }
        assertEquals("Big plans", summaryOf("---\n\n## **Big** [plans](https://example.com)\nmore"))
        // Text that never ends what it starts can't take forever.
        for (size in listOf(1_900, 30_000)) inlineOf("[a](https://a.example/${"x".repeat(size)})")
        for (piece in listOf("**a ", "*a ", "`a ", "[a", "_a ", "~~a ")) inlineOf(piece.repeat(5000))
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
