// Links to a page of a Wobbo server. They come from the bar on the website, see
// `web/src/lib/app-link.ts`, or from sharing the address of a page.

package com.timvisee.wobbo.data

import android.net.Uri
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** [page] is a path on the website. [user] is who opened it there, if that is known. */
data class Link(val server: String, val page: String, val user: String? = null) {
    /** The same page in the app. Nothing if it only is on the website. */
    val inApp: String?
        get() = page.takeIf { it.trim('/').substringBefore('/') in PAGES }

    /** Whether it looks like one of ours. The start page could be of anything. */
    val isLikely get() = inApp != null && page != "/"

    /** These are only on the website. */
    val isForBrowser get() = page.startsWith("/invite/") || page.startsWith("/shared/")

    /** Who to open it for. Someone else on the same server may not have access. */
    fun accountIn(accounts: List<Account>, current: String?): Account? {
        val there = accounts.filter { isSame(it.server, server) }
        return if (user != null) there.find { it.userId == user } else there.find { it.id == current } ?: there.firstOrNull()
    }

    companion object {
        private val PAGES = setOf("", "today", "inbox", "upcoming", "project", "task", "label", "assigned", "waiting", "completed", "plan", "trash", "activity", "statistics")

        /** From the bar on the website. Any page can make one of these, so don't do more than open it. */
        fun from(uri: Uri): Link? {
            val server = uri.getQueryParameter("server")?.toHttpUrlOrNull() ?: return null
            val page = uri.getQueryParameter("page")?.takeIf { it.startsWith("/") } ?: "/"
            return Link(originOf(server), page, uri.getQueryParameter("user"))
        }

        /** The first address in a text. Apps often share a title with it. */
        fun inText(text: String): Link? {
            val url = Regex("https?://[^\\s<>\"]+", RegexOption.IGNORE_CASE).find(text)?.value?.trimEnd('.', ',', ')')?.toHttpUrlOrNull() ?: return null
            // An open task is on top of another page there.
            val task = url.queryParameter("task")
            return Link(originOf(url), if (task != null) "/task/$task" else url.encodedPath)
        }

        /** The task that an address is about, if it's one of this server. */
        fun taskIn(url: String, server: String): String? {
            if ("task=" !in url) return null
            val address = url.toHttpUrlOrNull() ?: return null
            return address.queryParameter("task")?.takeIf { isSame(url, server) }
        }

        /** The page that an address is of, if it's one of this server that the app has. */
        fun pageIn(url: String, server: String): String? {
            val address = url.toHttpUrlOrNull()?.takeIf { it.query == null } ?: return null
            return Link(server, address.encodedPath).takeIf { it.isLikely && isSame(url, server) }?.inApp
        }

        /** Apart from HTTPS, as the account decides how to connect. */
        private fun isSame(one: String, other: String): Boolean {
            fun place(url: HttpUrl) = url.host to url.port.takeIf { it != HttpUrl.defaultPort(url.scheme) }
            return place(one.toHttpUrlOrNull() ?: return false) == place(other.toHttpUrlOrNull() ?: return false)
        }
    }
}
