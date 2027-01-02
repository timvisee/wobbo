package com.timvisee.wobbo

import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.lifecycleScope
import com.timvisee.wobbo.core.settingsOf
import com.timvisee.wobbo.data.Link
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.data.findServer
import com.timvisee.wobbo.notify.PushReceiver
import com.timvisee.wobbo.ui.Defaults
import com.timvisee.wobbo.ui.Device
import com.timvisee.wobbo.ui.Loading
import com.timvisee.wobbo.ui.Main
import com.timvisee.wobbo.ui.SignInAgain
import com.timvisee.wobbo.ui.Ui
import com.timvisee.wobbo.ui.Welcome
import com.timvisee.wobbo.ui.Welcoming
import com.timvisee.wobbo.ui.WobboTheme
import com.timvisee.wobbo.ui.addTask
import com.timvisee.wobbo.ui.defaults
import com.timvisee.wobbo.ui.isDark
import com.timvisee.wobbo.ui.linesIn
import com.timvisee.wobbo.ui.tones
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds

class MainActivity : ComponentActivity() {
    /** What a notification asks to open: an account and a page. */
    private var wanted by mutableStateOf<Pair<String, String>?>(null)
    /** Something that was shared, to add as a task once there is an account. */
    private var shared by mutableStateOf<String?>(null)
    /** What came with it, when it's a list. */
    private var sharedTitle: String? = null
    /** Whether to start with a new task, once the page is there. */
    private var adding by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Device.load(this)
        // Android ended the app in the background, so it continues where it was.
        for (id in savedInstanceState?.getStringArrayList("accounts").orEmpty()) {
            val pages = savedInstanceState?.getStringArrayList("pages $id").orEmpty()
            if (pages.isNotEmpty()) stacks.getOrPut(id) { mutableStateListOf<String>().apply { addAll(pages) } }
        }
        shared = savedInstanceState?.getString("shared")
        sharedTitle = savedInstanceState?.getString("sharedTitle")
        setContent {
            val dark = isDark(Device.theme)
            // Right away, so before a page that wants it otherwise.
            DisposableEffect(dark) {
                val style = SystemBarStyle.auto(0, 0) { dark }
                enableEdgeToEdge(style, style)
                onDispose {}
            }
            Content()
        }
        // From recent apps, it's the same as what was handled before.
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) handle(intent)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putStringArrayList("accounts", ArrayList(stacks.keys))
        outState.putString("shared", shared)
        outState.putString("sharedTitle", sharedTitle)
        for ((id, pages) in stacks) outState.putStringArrayList("pages $id", ArrayList(pages))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent) {
        val uri = intent.data
        if (intent.action == Intent.ACTION_VIEW && uri?.scheme == "com.timvisee.wobbo") {
            if (uri.path == "/open") Link.from(uri)?.let { link -> lifecycleScope.launch { if (!open(link)) Welcoming.offer(link) } }
            else Welcoming.finish(this, app.accounts, uri, ::show)
            return
        }
        if (intent.action == Intent.ACTION_PROCESS_TEXT) return receive(intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()?.trim().orEmpty(), selected = true)
        if (intent.action == Intent.ACTION_SEND) {
            val parts = listOf(Intent.EXTRA_SUBJECT, Intent.EXTRA_TEXT).mapNotNull { intent.getCharSequenceExtra(it)?.toString()?.trim()?.ifEmpty { null } }
            // Some repeat the title in the text.
            val repeats = parts.size == 2 && parts[0] in parts[1]
            val lists = parts.size == 2 && linesIn(parts[1]).isNotEmpty()
            receive(if (repeats || lists) parts[1] else parts.joinToString(" "), title = parts.firstOrNull()?.takeIf { lists && !repeats })
            return
        }
        if (intent.action != OPEN) return
        val page = intent.getStringExtra("page") ?: "/today"
        val adds = intent.getBooleanExtra("add", false)
        val account = intent.getStringExtra("account")
        // From a shortcut, which is for the account that was open last.
        if (account == null) return lifecycleScope.launch {
            app.accounts.start()
            app.accounts.current.value?.let { Welcoming.cancel(); wanted = it.id to page; adding = adds }
        }.let {}
        // This is about an account that is there already, so don't leave it behind adding another one.
        Welcoming.cancel()
        wanted = account to page
        adding = adds
    }

    private fun show(account: String, link: Link) {
        // The rest is only on the website.
        val page = link.inApp ?: return
        wanted = account to page
    }

    /** Whether someone here uses that server. */
    private suspend fun open(link: Link): Boolean {
        app.accounts.start()
        val account = link.accountIn(app.accounts.all.value.orEmpty(), app.accounts.current.value?.id) ?: return false
        Welcoming.cancel()
        show(account.id, link)
        return true
    }

    private fun openInBrowser(text: String) {
        val url = Regex("https?://\\S+").find(text)?.value ?: return
        runCatching { CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(this, Uri.parse(url)) }
    }

    private fun receive(text: String, selected: Boolean = false, title: String? = null) {
        if (text.isEmpty()) return
        // Apps share an address along with a title, but a sentence that someone selected is what they want.
        val link = if (selected && text.any { it.isWhitespace() }) null else Link.inText(text)
        lifecycleScope.launch {
            if (link != null && link.inApp != null && open(link)) return@launch
            // An invite or a guest link of a server that someone here uses.
            if (link != null && link.isForBrowser && app.accounts.run { start(); link.accountIn(all.value.orEmpty(), null) } != null) return@launch openInBrowser(text)
            // Ask the server whether it's Wobbo, but only when it looks like that.
            if (link != null && link.isLikely && runCatching { findServer(link.server, 4.seconds) }.isSuccess) return@launch Welcoming.offer(link)
            Welcoming.cancel()
            sharedTitle = title
            shared = text
        }
    }

    @Composable
    private fun Content() {
        val accounts = app.accounts
        val all by accounts.all.collectAsState()
        val space by accounts.current.collectAsState()
        val known = all
        val current = space
        LaunchedEffect(wanted, known) { wanted?.let { (id) -> if (known != null) if (known.any { it.id == id }) accounts.open(id) else wanted = null } }
        when {
            known == null -> WobboTheme(dark = isDark(Device.theme)) { Box(Modifier.fillMaxSize().background(tones.background)) }
            current == null || Welcoming.adding -> Welcome(current != null)
            known.find { it.id == current.id }?.session == null -> SignInAgain(current)
            current.isEmpty -> WobboTheme(dark = isDark(Device.theme)) { Box(Modifier.fillMaxSize().background(tones.background)) { Loading() } }
            // It's another one after the server moved to HTTPS.
            else -> key(current.id, current.api.server) { Account(current) }
        }
    }

    @Composable
    private fun Account(space: Space) {
        val scope = rememberCoroutineScope()
        val ui = remember { Ui(this@MainActivity, space, scope, stacks.getOrPut(space.id) { mutableStateListOf("/${settingsOf(space.state.value.user).home}") }) }
        LaunchedEffect(wanted) {
            val (id, page) = wanted ?: return@LaunchedEffect
            if (id != space.id) return@LaunchedEffect
            wanted = null
            val adds = adding
            adding = false
            // That is what was asked for.
            if (adds && ui.sheets.any { it.adds }) return@LaunchedEffect
            // They would stay on top of it.
            ui.closeSheets()
            // That is only on the website.
            if (page.startsWith("/admin")) ui.web(page) else ui.open(page)
            if (adds) ui.addTask(ui.defaults())
        }
        LaunchedEffect(shared) {
            val text = shared ?: return@LaunchedEffect
            shared = null
            ui.addTask(Defaults(text = text, title = sharedTitle))
        }
        LaunchedEffect(Unit) { PushReceiver.renew(this@MainActivity, space) }
        Main(ui)
    }

    companion object {
        const val OPEN = "com.timvisee.wobbo.OPEN"

        /** What was open in each account, for as long as the app runs. */
        private val stacks = HashMap<String, androidx.compose.runtime.snapshots.SnapshotStateList<String>>()
    }
}
