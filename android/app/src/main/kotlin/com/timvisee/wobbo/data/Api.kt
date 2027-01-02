// Talks to the server, see `web/src/lib/api.ts`.

package com.timvisee.wobbo.data

import android.os.Build
import com.timvisee.wobbo.BuildConfig
import com.timvisee.wobbo.core.json
import com.timvisee.wobbo.core.text
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/**
 * [status] is zero if the server could not be reached. [blocked] is when something in between answered with a page, most
 * likely to sign in. [reason] is what went wrong with the connection, for people who can fix that.
 */
class ApiError(override val message: String, val status: Int, val blocked: Boolean = false, val reason: String? = null) : Exception(message) {
    val isUnreachable get() = status == 0
}

const val CLOSED = 503
private const val UNREACHABLE = "Can’t reach the server"

/** What the server shows in the list of devices, see `web/src/lib/device.ts`. */
val USER_AGENT = "Wobbo/${BuildConfig.VERSION_NAME} (Android ${Build.VERSION.RELEASE}; ${Build.MODEL})".filter { it in ' '..'~' }

class Answer(val body: ByteArray, val tag: String?, val unchanged: Boolean, val cookies: List<String>) {
    val text get() = body.decodeToString()
    /** When this is a new one, such as after choosing another password. */
    val session get() = cookies.firstNotNullOfOrNull { cookie -> cookie.substringBefore(';').takeIf { it.startsWith("session=") }?.substringAfter('=')?.ifEmpty { null } }
}

/** [server] is where it is, without a slash at the end. */
class Api(val server: String, private val session: () -> String?) {
    /** Send a request, on behalf of a specific user if given. [at] is when it was done, if that is a while ago. */
    suspend fun send(method: String, path: String, body: JsonElement? = null, user: String? = null, at: Long? = null, known: String? = null, quick: Boolean = false): Answer {
        val request = Request.Builder().url("$server/api$path").method(method, body?.toString()?.toRequestBody(JSON) ?: if (method in listOf("POST", "PUT", "PATCH")) ByteArray(0).toRequestBody() else null)
            .header("user-agent", USER_AGENT)
        session()?.let { request.header("cookie", "session=$it") }
        user?.let { request.header("x-wobbo-user", it) }
        known?.let { request.header("if-none-match", it) }
        val ago = if (at != null) System.currentTimeMillis() - at else 0
        if (ago > 5000) request.header("x-wobbo-ago", "$ago")
        val (response, bytes) = try {
            (if (quick) impatient else client).newCall(request.build()).await()
        } catch (error: IOException) {
            throw ApiError(UNREACHABLE, 0, reason = error.message ?: error.javaClass.simpleName)
        }
        // Something else answered, such as a proxy while the server is down.
        if (response.header("x-wobbo") == null) {
            val page = response.isRedirect || (response.isSuccessful && response.header("content-type")?.contains("html") == true)
            throw ApiError(UNREACHABLE, 0, page)
        }
        if (response.isSuccessful || response.code == 304) return Answer(bytes, response.header("etag"), response.code == 304, response.headers("set-cookie"))
        // Not all errors come with an explanation.
        val reason = runCatching { (json.parseToJsonElement(bytes.decodeToString()) as JsonObject)["error"].text }.getOrNull()
        throw ApiError(reason ?: "Something went wrong (${response.code})", response.code)
    }

    suspend fun <T> get(path: String, type: KSerializer<T>): T = decode(send("GET", path).text, type)

    /** Whether the server itself can be reached, apart from what was asked of it. */
    suspend fun isReachable(): Boolean = try {
        send("GET", "/auth", quick = true)
        true
    } catch (error: ApiError) {
        !error.isUnreachable
    }

    /** Hear about changes until the connection is lost. */
    fun events(): Call = patient.newCall(
        Request.Builder().url("$server/api/events").header("user-agent", USER_AGENT).header("accept", "text/event-stream").header("cookie", "session=${session()}").build(),
    )

    companion object {
        private val JSON = "application/json".toMediaType()
        private val client = OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS).writeTimeout(20, TimeUnit.SECONDS)
            // Our server never does that here, so this leads to the login page of something else.
            .followRedirects(false).build()
        private val impatient = client.newBuilder().callTimeout(6, TimeUnit.SECONDS).build()
        /** The server says something every now and then, also when nothing changes. */
        private val patient = client.newBuilder().readTimeout(90, TimeUnit.SECONDS).build()

        fun <T> decode(text: String, type: KSerializer<T>): T = try {
            json.decodeFromString(type, text)
        } catch (error: IllegalArgumentException) {
            throw ApiError(UNREACHABLE, 0)
        }

        private suspend fun Call.await(): Pair<Response, ByteArray> = suspendCancellableCoroutine { continuation ->
            continuation.invokeOnCancellation { cancel() }
            enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) = continuation.resumeWithException(e)
                override fun onResponse(call: Call, response: Response) {
                    try {
                        val bytes = response.use { it.body.bytes() }
                        continuation.resume(response to bytes)
                    } catch (error: IOException) {
                        continuation.resumeWithException(error)
                    }
                }
            })
        }
    }
}
