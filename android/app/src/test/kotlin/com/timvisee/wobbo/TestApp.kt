package com.timvisee.wobbo

import androidx.work.Configuration
import com.timvisee.wobbo.data.Vault
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import java.util.concurrent.CopyOnWriteArrayList

/** The real one needs the hardware of a device. */
object OpenVault : Vault {
    override fun close(secret: String) = secret.encodeToByteArray()
    override fun open(closed: ByteArray) = closed.decodeToString()
}

class TestApp : App(), Configuration.Provider {
    override fun vault(): Vault = OpenVault

    /** This normally happens before the app starts, which tests skip. */
    override val workManagerConfiguration = Configuration.Builder().build()
}

/** What arrived at the server. */
class Received(val method: String, val path: String, val body: String, val user: String?, val cookie: String?) {
    val json get() = com.timvisee.wobbo.core.json.parseToJsonElement(body) as JsonObject
    override fun toString() = "$method $path"
}

/** Answers like the server does. */
class FakeServer : Dispatcher(), AutoCloseable {
    private val server = MockWebServer().also {
        it.dispatcher = this
        it.start()
    }
    val address = server.url("/").toString().trimEnd('/')
    val received = CopyOnWriteArrayList<Received>()
    val changes get() = received.filter { it.method != "GET" }

    @Volatile
    var isDown = false

    @Volatile
    var state = """{"user":{"id":"anna","name":"Anna"},"projects":[{"id":"inbox","name":"Inbox","is_inbox":true}],"tasks":[{"id":"milk","project_id":"inbox","content":"Milk"}]}"""

    /** Answers to something else than usual, by method and path. */
    @Volatile
    var answers: Map<String, MockResponse> = emptyMap()

    /** Runs before a request is answered. */
    @Volatile
    var meanwhile: (String) -> Unit = {}

    fun answer(status: Int, body: String = "", vararg headers: Pair<String, String>) =
        MockResponse.Builder().code(status).body(body).addHeader("x-wobbo", "1").apply { headers.forEach { (name, value) -> addHeader(name, value) } }.build()
    fun refuse(status: Int, error: String) = answer(status, """{"error":"$error"}""")

    override fun dispatch(request: RecordedRequest): MockResponse {
        if (isDown) return MockResponse.Builder().onResponseStart(SocketEffect.ShutdownConnection).build()
        val path = request.url.encodedPath.removePrefix("/api")
        received += Received(request.method, path, request.body?.utf8().orEmpty(), request.headers["x-wobbo-user"], request.headers["cookie"])
        meanwhile("${request.method} $path")
        return answers["${request.method} $path"] ?: when (path) {
            "/state" -> answer(200, state)
            "/auth" -> answer(200, """{"app":true}""")
            else -> answer(200, "{}")
        }
    }

    override fun close() = server.close()
}

/** Wait for something that happens in the background. */
fun eventually(what: String, test: () -> Boolean) = runBlocking {
    try {
        withTimeout(10_000) { while (!test()) delay(10) }
    } catch (error: kotlinx.coroutines.TimeoutCancellationException) {
        throw AssertionError("Didn't happen: $what")
    }
}
