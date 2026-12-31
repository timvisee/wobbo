package com.timvisee.wobbo.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.KeyInjectionScope
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.test.withKeyDown
import com.timvisee.wobbo.core.Parsed
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalTestApi::class, ExperimentalComposeUiApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [35])
class FieldTest {
    @get:Rule
    val compose = createComposeRule()
    private var value by mutableStateOf("")

    /** Everything before the screen gets to change once. */
    private fun quickly(name: String, keys: KeyInjectionScope.() -> Unit) {
        val node = compose.onNodeWithContentDescription(name)
        node.requestFocus()
        compose.waitForIdle()
        compose.mainClock.autoAdvance = false
        node.performKeyInput(keys)
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
    }
    private fun KeyInjectionScope.milk() = listOf(Key.M, Key.I, Key.L, Key.K).forEach { pressKey(it) }

    @Test
    fun `fast typing keeps every letter`() {
        var done = ""
        compose.setContent { WobboTheme { Field(value, { value = it }, label = "Name", sentences = false) { done = value } } }
        quickly("Name") {
            milk()
            pressKey(Key.Enter)
        }
        assertEquals("milk" to "milk", value to done)
        // Undoing is a change too.
        quickly("Name") { withKeyDown(Key.CtrlLeft) { pressKey(Key.Z) } }
        compose.onNodeWithContentDescription("Name").assertTextEquals(value)
        compose.runOnIdle { value = "bread" }
        compose.onNodeWithContentDescription("Name").assertTextEquals("bread")
        quickly("Name") { pressKey(Key.S) }
        assertEquals("breads", value)
    }

    @Test
    fun `leaves out what does not belong`() {
        compose.setContent { WobboTheme { Field(value, { value = it }, label = "Uses", max = 4, clean = { it.filter(Char::isDigit) }) } }
        compose.onNodeWithContentDescription("Uses").performTextInput("1a2b3c456")
        assertEquals("1234", value)
        compose.onNodeWithContentDescription("Uses").assertTextEquals("1234")
    }

    @Test
    fun `a name is a single line`() {
        val typed = Typed("")
        val submitted = mutableListOf<String>()
        val pasted = mutableListOf<String>()
        compose.setContent {
            WobboTheme {
                TaskText(typed, Parsed(typed.text), onPaste = { pasted += it; it.startsWith("One") }) {
                    submitted += typed.text
                    typed.set("")
                }
            }
        }
        quickly("Task name") {
            milk()
            pressKey(Key.Enter)
        }
        assertEquals(listOf("milk"), submitted)
        assertEquals("", typed.text)
        // Some keyboards on screen send this instead of the key.
        compose.onNodeWithContentDescription("Task name").performTextInput("eggs")
        compose.onNodeWithContentDescription("Task name").performTextInput("\n")
        compose.waitForIdle()
        assertEquals(listOf("milk", "eggs"), submitted)
        compose.onNodeWithContentDescription("Task name").performTextInput("One\nTwo")
        assertEquals(listOf("One\nTwo") to "", pasted to typed.text)
        compose.onNodeWithContentDescription("Task name").performTextInput("A\nB")
        assertEquals("A B", typed.text)
    }

    @Test
    fun `lists go on`() {
        compose.setContent { WobboTheme { MultilineField(value, { value = it }, "Description") } }
        val node = compose.onNodeWithContentDescription("Description")
        node.performTextInput("- milk")
        node.performTextInput("\n")
        assertEquals("- milk\n- ", value)
        node.performTextInput("\n")
        assertEquals("- milk\n", value)
    }
}
