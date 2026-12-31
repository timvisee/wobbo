package com.timvisee.wobbo.data

import com.timvisee.wobbo.FakeServer
import com.timvisee.wobbo.TestApp
import com.timvisee.wobbo.core.text
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.net.InetAddress
import java.net.ServerSocket
import java.security.MessageDigest
import java.util.Base64
import kotlin.time.Duration.Companion.seconds

@RunWith(RobolectricTestRunner::class)
@Config(application = TestApp::class, sdk = [35])
class SignInTest {
    private val server = FakeServer()

    @After
    fun tearDown() = server.close()

    private fun problemWith(address: String): ApiError = runBlocking {
        try {
            findServer(address)
        } catch (error: ApiError) {
            return@runBlocking error
        }
        throw AssertionError("$address works")
    }

    @Test
    fun `addresses are what people type`() {
        assertEquals(listOf("https://todo.example.com", "http://todo.example.com"), serverAddresses(" todo.example.com/ "))
        assertEquals(listOf("http://10.0.2.239:8766"), serverAddresses("http://10.0.2.239:8766/today"))
        // Someone who asks for encryption never gets less.
        assertEquals(listOf("https://todo.example.com"), serverAddresses("HTTPS://Todo.example.com:443"))
        assertEquals(emptyList<String>(), serverAddresses("not an address"))
        assertEquals(emptyList<String>(), serverAddresses(""))
    }

    @Test
    fun `knows what is on the local network`(): Unit = runBlocking {
        for (address in listOf("10.0.2.239:8766", "192.168.1.5", "172.20.0.2", "100.100.1.1", "169.254.3.4", "[fd12::1]", "[fe80::1]", "wobbo.local")) assertTrue(address, isLocal("http://$address"))
        for (address in listOf("151.218.1.135", "172.32.0.1", "100.128.0.1", "127.0.0.1", "[2a10:3781::1]")) assertFalse(address, isLocal("http://$address"))
    }

    @Test
    fun `finds out what is at an address`(): Unit = runBlocking {
        assertEquals(server.address, findServer(server.address).address)
        server.answers = mapOf("GET /auth" to server.answer(200, "{}"))
        assertTrue("too old" in problemWith(server.address).message)
        server.answers = mapOf("GET /auth" to server.answer(200, """{"needs_setup":true}"""))
        assertTrue("set up" in problemWith(server.address).message)
        server.answers = mapOf("GET /auth" to MockResponse.Builder().addHeader("content-type", "text/html").body("<h1>Router</h1>").build())
        assertTrue("something else" in problemWith(server.address).message)
        server.isDown = true
        assertTrue("can’t be reached" in problemWith(server.address).message)
    }

    @Test
    fun `gives up on what never answers`(): Unit = ServerSocket(0, 5, InetAddress.getLoopbackAddress()).use { silent ->
        val start = System.nanoTime()
        try {
            runBlocking { findServer("127.0.0.1:${silent.localPort}", 1.seconds) }
            fail()
        } catch (error: ApiError) {
            assertTrue(error.isUnreachable)
            assertEquals("HTTPS: No answer within 1 s\nHTTP: No answer within 1 s", error.reason)
        }
        // Both at the same time.
        assertTrue(System.nanoTime() - start < 1_900_000_000)
    }

    @Test
    fun `only the hash of the secret goes through the browser`(): Unit = runBlocking {
        val attempt = Attempt.to(server.address)
        assertNotEquals(attempt.verifier, Attempt.to(server.address).verifier)
        assertTrue(attempt.verifier !in attempt.page.toString())
        val hash = MessageDigest.getInstance("SHA-256").digest(attempt.verifier.encodeToByteArray())
        assertEquals(Base64.getUrlEncoder().withoutPadding().encodeToString(hash), attempt.page.getQueryParameter("challenge"))

        server.answers = mapOf("POST /auth/app/token" to server.answer(204, "", "set-cookie" to "session=fresh; HttpOnly; Path=/"))
        val signedIn = exchange(attempt, "the code")
        assertEquals("fresh", signedIn.session)
        assertEquals("Anna", signedIn.data.user?.name)
        val sent = server.changes.single().json
        assertEquals("the code" to attempt.verifier, sent["code"].text to sent["verifier"].text)
    }

    @Test
    fun `an expired code says so`(): Unit = runBlocking {
        server.answers = mapOf("POST /auth/app/token" to server.refuse(400, "Signing in took too long, please try again"))
        try {
            exchange(Attempt.to(server.address), "old")
            fail()
        } catch (error: ApiError) {
            assertEquals("Signing in took too long, please try again", error.message)
        }
    }
}
