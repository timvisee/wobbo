package com.timvisee.wobbo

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
import com.timvisee.wobbo.ui.isDark
import com.timvisee.wobbo.ui.tones
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds

class MainActivity : ComponentActivity() {
    /** What a notification asks to open: an account and a page. */
    private var wanted by mutableStateOf<Pair<String, String>?>(null)
    /** Something that was shared, to add as a task once there is an account. */
    private var shared by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Device.load(this)
        setContent {
            val dark = isDark(Device.theme)
            LaunchedEffect(dark) {
                val style = SystemBarStyle.auto(0, 0) { dark }
                enableEdgeToEdge(style, style)
            }
            Content()
        }
        if (savedInstanceState == null) handle(intent)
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
        if (intent.action == Intent.ACTION_SEND) {
            val parts = listOf(Intent.EXTRA_SUBJECT, Intent.EXTRA_TEXT).mapNotNull { intent.getCharSequenceExtra(it)?.toString()?.replace(Regex("\\s+"), " ")?.trim()?.ifEmpty { null } }
            // Some repeat the title in the text.
            receive(if (parts.size == 2 && parts[0] in parts[1]) parts[1] else parts.joinToString(" "))
            return
        }
        val account = intent.getStringExtra("account") ?: return
        if (intent.action == OPEN) wanted = account to (intent.getStringExtra("page") ?: "/today")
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

    private fun receive(text: String) {
        if (text.isEmpty()) return
        val link = Link.inText(text)
        lifecycleScope.launch {
            if (link != null && link.inApp != null && open(link)) return@launch
            // Ask the server whether it's Wobbo, but only when it looks like that.
            if (link != null && link.isLikely && runCatching { findServer(link.server, 4.seconds) }.isSuccess) return@launch Welcoming.offer(link)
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
            else -> key(current.id) { Account(current) }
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
            // That is only on the website.
            if (page.startsWith("/admin")) ui.web(page) else ui.open(page)
        }
        LaunchedEffect(shared) {
            val text = shared ?: return@LaunchedEffect
            shared = null
            ui.addTask(Defaults(text = text))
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
