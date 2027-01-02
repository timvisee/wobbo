// Signing in happens on the website, in the browser. That works with everything
// that the server supports, such as single sign-on, and the app never sees a
// password. The browser returns with a code, see `src/app_sign_in.rs`.

package com.timvisee.wobbo.data

import android.net.Uri
import android.os.Build
import com.timvisee.wobbo.core.AuthInfo
import com.timvisee.wobbo.core.Data
import com.timvisee.wobbo.core.jsonOf
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** Where a server may be, given what someone typed. HTTPS comes first, unless they asked for something else. */
fun serverAddresses(typed: String): List<String> {
    val text = typed.trim().trimEnd('/')
    val schemes = if (text.startsWith("http://", true) || text.startsWith("https://", true)) listOf("") else listOf("https://", "http://")
    return schemes.mapNotNull { "$it$text".toHttpUrlOrNull()?.takeIf { url -> url.host.isNotEmpty() && ' ' !in text }?.let(::originOf) }
}

internal fun originOf(url: HttpUrl): String {
    val host = if (':' in url.host) "[${url.host}]" else url.host
    return "${url.scheme}://$host" + if (url.port == HttpUrl.defaultPort(url.scheme)) "" else ":${url.port}"
}

val String.isEncrypted get() = startsWith("https://")

class FoundServer(val address: String, val info: AuthInfo)

/** Look for a server, for as long as [patience]. Throws an error that explains what is wrong. */
suspend fun findServer(typed: String, patience: Duration = 10.seconds): FoundServer = coroutineScope {
    val addresses = serverAddresses(typed).ifEmpty { throw ApiError("That isn’t an address. It looks like todo.example.com", 0) }
    // All at once, as one that is blocked doesn't answer at all. The first is still the one we want most.
    val attempts = addresses.map { address ->
        async {
            try {
                val info = withTimeoutOrNull(patience) { Api(address) { null }.get("/auth", AuthInfo.serializer()) }
                if (info != null) Result.success(FoundServer(address, info)) else Result.failure(ApiError("", 0, reason = "No answer within ${patience.inWholeSeconds} s"))
            } catch (error: ApiError) {
                Result.failure(error)
            }
        }
    }
    try {
        val errors = mutableListOf<ApiError>()
        for (attempt in attempts) {
            val found = attempt.await().getOrElse { errors += it as ApiError; null }
            if (found == null) {
                if (!errors.last().isUnreachable) throw errors.last()
                continue
            }
            if (found.info.needsSetup) throw ApiError("This server isn’t set up yet. Open it in your browser first", 400)
            if (!found.info.app) throw ApiError("This server is too old for the app. It has to be updated first", 400)
            return@coroutineScope found
        }
        val blocked = errors.any { it.blocked }
        throw ApiError(
            if (blocked) "There is something else at this address, or it asks to sign in first" else "There is no Wobbo server at this address, or it can’t be reached", 0, blocked,
            errors.mapIndexedNotNull { index, error -> error.reason?.let { "${addresses[index].substringBefore(':').uppercase()}: $it" } }.joinToString("\n").ifEmpty { null },
        )
    } finally {
        attempts.forEach { it.cancel() }
    }
}

/** Someone who went to the browser to sign in. The [verifier] shows that it was us who asked, like PKCE. */
class Attempt(val server: String, val state: String, val verifier: String, /** Who signs in again. */ val email: String? = null) {
    /** The page to open. */
    val page: Uri
        get() = Uri.parse("$server/connect-app").buildUpon()
            .appendQueryParameter("challenge", encode(MessageDigest.getInstance("SHA-256").digest(verifier.encodeToByteArray())))
            .appendQueryParameter("state", state).appendQueryParameter("device", Build.MODEL).apply { email?.let { appendQueryParameter("email", it) } }.build()

    companion object {
        private fun encode(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
        private fun random() = encode(ByteArray(32).also(SecureRandom()::nextBytes))
        fun to(server: String, email: String? = null) = Attempt(server, random(), random(), email)
    }
}

/** What came back from signing in. */
class SignedIn(val server: String, val session: String, val data: Data)

suspend fun exchange(attempt: Attempt, code: String): SignedIn {
    val answer = Api(attempt.server) { null }.send("POST", "/auth/app/token", jsonOf("code" to code, "verifier" to attempt.verifier))
    val session = answer.session
        ?: throw ApiError("The server didn’t sign you in. Please try again", 500)
    val data = Api(attempt.server) { session }.get("/state", Data.serializer())
    if (data.user == null) throw ApiError("The server didn’t sign you in. Please try again", 500)
    return SignedIn(attempt.server, session, data)
}
