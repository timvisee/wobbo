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
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/** Where a server may be, given what someone typed. HTTPS comes first, unless they asked for something else. */
fun serverAddresses(typed: String): List<String> {
    val text = typed.trim().trimEnd('/')
    val schemes = if (text.startsWith("http://", true) || text.startsWith("https://", true)) listOf("") else listOf("https://", "http://")
    return schemes.mapNotNull { "$it$text".toHttpUrlOrNull()?.takeIf { url -> url.host.isNotEmpty() && ' ' !in text }?.let(::originOf) }
}

private fun originOf(url: HttpUrl): String {
    val host = if (':' in url.host) "[${url.host}]" else url.host
    return "${url.scheme}://$host" + if (url.port == HttpUrl.defaultPort(url.scheme)) "" else ":${url.port}"
}

val String.isEncrypted get() = startsWith("https://")

class FoundServer(val address: String, val info: AuthInfo)

/** Look for a server. Throws an error that explains what is wrong. */
suspend fun findServer(typed: String): FoundServer {
    val addresses = serverAddresses(typed).ifEmpty { throw ApiError("That isn’t an address. It looks like todo.example.com", 0) }
    var blocked = false
    for (address in addresses) {
        try {
            val info = Api(address) { null }.get("/auth", AuthInfo.serializer())
            if (info.needsSetup) throw ApiError("This server isn’t set up yet. Open it in your browser first", 400)
            if (!info.app) throw ApiError("This server is too old for the app. It has to be updated first", 400)
            return FoundServer(address, info)
        } catch (error: ApiError) {
            if (!error.isUnreachable) throw error
            blocked = blocked || error.blocked
        }
    }
    throw ApiError(if (blocked) "There is something else at this address, or it asks to sign in first" else "There is no Wobbo server at this address, or it can’t be reached", 0)
}

/** Someone who went to the browser to sign in. The [verifier] shows that it was us who asked, like PKCE. */
class Attempt(val server: String, val state: String, val verifier: String) {
    /** The page to open. */
    val page: Uri
        get() = Uri.parse("$server/connect-app").buildUpon()
            .appendQueryParameter("challenge", encode(MessageDigest.getInstance("SHA-256").digest(verifier.encodeToByteArray())))
            .appendQueryParameter("state", state).appendQueryParameter("device", Build.MODEL).build()

    companion object {
        private fun encode(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
        private fun random() = encode(ByteArray(32).also(SecureRandom()::nextBytes))
        fun to(server: String) = Attempt(server, random(), random())
    }
}

/** What came back from signing in. */
class SignedIn(val server: String, val session: String, val data: Data)

suspend fun exchange(attempt: Attempt, code: String): SignedIn {
    val answer = Api(attempt.server) { null }.send("POST", "/auth/app/token", jsonOf("code" to code, "verifier" to attempt.verifier))
    val session = answer.cookies.firstNotNullOfOrNull { cookie -> cookie.substringBefore(';').takeIf { it.startsWith("session=") }?.substringAfter('=') }
        ?: throw ApiError("The server didn’t sign you in. Please try again", 500)
    val data = Api(attempt.server) { session }.get("/state", Data.serializer())
    if (data.user == null) throw ApiError("The server didn’t sign you in. Please try again", 500)
    return SignedIn(attempt.server, session, data)
}
