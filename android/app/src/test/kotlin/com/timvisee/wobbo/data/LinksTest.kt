package com.timvisee.wobbo.data

import android.net.Uri
import com.timvisee.wobbo.TestApp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [35])
class LinksTest {
    private fun account(id: String, server: String, user: String) = Account(id, server, user, user, "$user@example.com", "secret")
    private val accounts = listOf(account("1", "https://todo.example.com", "anna"), account("2", "https://todo.example.com", "sam"), account("3", "http://10.0.0.2:8080", "anna"))

    @Test
    fun `finds a page in what is shared`() {
        assertEquals(Link("https://todo.example.com", "/project/a1"), Link.inText("https://todo.example.com/project/a1"))
        assertEquals(Link("http://10.0.0.2:8080", "/task/t1"), Link.inText("Milk · Wobbo http://10.0.0.2:8080/today?task=t1."))
        assertNull(Link.inText("Buy milk at example.com"))
    }

    @Test
    fun `reads what the website makes`() {
        val link = Link.from(Uri.parse("com.timvisee.wobbo:/open?server=https%3A%2F%2Ftodo.example.com&page=%2Flabel%2Fa%2520b&user=sam"))
        assertEquals(Link("https://todo.example.com", "/label/a%20b", "sam"), link)
        for (bad in listOf("", "server=nothing", "server=file%3A%2F%2F%2Fetc", "server=javascript%3Aalert(1)")) assertNull(bad, Link.from(Uri.parse("com.timvisee.wobbo:/open?$bad")))
        assertEquals("/", Link.from(Uri.parse("com.timvisee.wobbo:/open?server=https%3A%2F%2Ftodo.example.com&page=evil"))?.page)
    }

    @Test
    fun `picks the account that it is for`() {
        fun pick(server: String, user: String? = null, current: String? = null) = Link(server, "/today", user).accountIn(accounts, current)?.id
        assertEquals("2", pick("https://todo.example.com", "sam", "1"))
        assertEquals("2", pick("https://todo.example.com", current = "2"))
        assertEquals("1", pick("http://TODO.example.com", current = "3"))
        assertEquals("3", pick("http://10.0.0.2:8080"))
        assertNull(pick("http://10.0.0.2"))
        // Someone else may not have access to it.
        assertNull(pick("https://todo.example.com", "eve"))
        assertNull(pick("https://todo.example.com.evil.com"))
    }

    @Test
    fun `opens pages of its own server`() {
        fun page(url: String) = Link.pageIn(url, "https://todo.example.com")
        assertEquals("/plan", page("https://todo.example.com/plan"))
        assertEquals("/project/a1", page("http://todo.example.com/project/a1"))
        for (other in listOf("https://todo.example.com", "https://todo.example.com/shared/x", "https://todo.example.com/plan?from=app", "https://example.com/plan", "mailto:a@b.com")) assertNull(other, page(other))
    }

    @Test
    fun `knows which pages it has`() {
        for (page in listOf("/", "/today", "/task/t1", "/project/a1", "/label/a%20b")) assertEquals(page, Link("https://a.com", page).inApp)
        for (page in listOf("/settings/api", "/admin", "/invite/x", "/news/today")) assertNull(page, Link("https://a.com", page).inApp)
        assertFalse(Link("https://a.com", "/").isLikely)
        assertTrue(Link("https://a.com", "/today").isLikely)
    }
}
