// Signing in. That happens in the browser, on the server that someone chooses here.

package com.timvisee.wobbo.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.app
import com.timvisee.wobbo.data.Accounts
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.data.Attempt
import com.timvisee.wobbo.data.FoundServer
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.data.exchange
import com.timvisee.wobbo.data.findServer
import com.timvisee.wobbo.data.isEncrypted
import com.timvisee.wobbo.data.isLocal
import com.timvisee.wobbo.data.lacksLocalNetwork
import com.timvisee.wobbo.data.LOCAL_NETWORK
import com.timvisee.wobbo.data.Link
import com.timvisee.wobbo.data.serverAddresses
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds

/** Signing in, which goes on while the browser is open. */
object Welcoming {
    /** Another account, while there is one. */
    var adding by mutableStateOf(false)
    var address by mutableStateOf("")
    var busy by mutableStateOf(false)
    var error by mutableStateOf("")
    /** The technical side of it. */
    var reason by mutableStateOf<String?>(null)
    /** Android doesn't let us reach servers nearby, which may be why it failed. */
    var kept by mutableStateOf(false)
    /** What to open after signing in. */
    var next by mutableStateOf<Link?>(null)
    /** One without encryption, which has to be confirmed. */
    var doubtful by mutableStateOf<FoundServer?>(null)

    private fun prefs(context: Context) = context.getSharedPreferences("sign-in", Context.MODE_PRIVATE)

    /** [allow] asks for access to the local network. */
    fun find(context: Context, scope: CoroutineScope, allow: suspend () -> Boolean, typed: String = address) {
        if (busy || typed.isBlank()) return
        busy = true
        error = ""
        reason = null
        kept = false
        scope.launch {
            try {
                var asked = false
                var refused = false
                if (context.lacksLocalNetwork() && serverAddresses(typed).firstOrNull()?.let { isLocal(it) } == true) {
                    asked = true
                    refused = !allow()
                }
                val found = try {
                    // It most likely won't answer then, though a VPN may still work.
                    if (refused) findServer(typed, 3.seconds) else findServer(typed)
                } catch (failure: ApiError) {
                    // Not everything on the local network looks like it.
                    if (failure.isUnreachable && !asked && context.lacksLocalNetwork() && allow()) findServer(typed) else throw failure
                }
                if (found.address.isEncrypted) open(context, found.address) else doubtful = found
            } catch (failure: ApiError) {
                error = failure.message
                reason = failure.reason
                kept = failure.isUnreachable && context.lacksLocalNetwork()
            }
            busy = false
        }
    }

    fun open(context: Context, server: String) {
        doubtful = null
        val attempt = Attempt.to(server)
        // The app can be stopped while someone is in the browser.
        prefs(context).edit().putString("server", server).putString("state", attempt.state).putString("verifier", attempt.verifier).putLong("at", System.currentTimeMillis()).commit()
        try {
            CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(context, attempt.page)
        } catch (failure: android.content.ActivityNotFoundException) {
            error = "There is no browser on this device, which you need to sign in"
        }
    }

    /** Someone opened a [link] to a server that they don't use here yet. Nothing is sent there until they continue. */
    fun offer(link: Link) {
        next = link
        address = link.server
        error = ""
        reason = null
        kept = false
        doubtful = null
        adding = true
    }

    /** Not anymore. */
    fun cancel() {
        adding = false
        next = null
    }

    /** The browser came back. */
    fun finish(context: Context, accounts: Accounts, uri: Uri, open: (String, Link) -> Unit) {
        val saved = prefs(context)
        val server = saved.getString("server", null)
        val state = saved.getString("state", null)
        val verifier = saved.getString("verifier", null)
        val recent = System.currentTimeMillis() - saved.getLong("at", 0) < 60 * 60_000
        val code = uri.getQueryParameter("code")
        // Not something that we asked for.
        if (server == null || state == null || verifier == null || code == null || !recent || uri.getQueryParameter("state") != state) return
        saved.edit().clear().apply()
        busy = true
        error = ""
        context.app.scope.launch {
            try {
                val space = accounts.add(exchange(Attempt(server, state, verifier), code))
                next?.let { link -> if (link.accountIn(listOf(space.account), null) != null) open(space.id, link) }
                next = null
                adding = false
                address = ""
            } catch (failure: ApiError) {
                error = if (failure.isUnreachable) "The connection was lost. Please try again" else failure.message
            }
            busy = false
        }
    }
}

/** Asks for access to the local network, and waits for the answer. */
@Composable
fun rememberLocalNetwork(): suspend () -> Boolean {
    var answer by remember { mutableStateOf<CompletableDeferred<Boolean>?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { answer?.complete(it) }
    return remember(launcher) {
        {
            val next = CompletableDeferred<Boolean>()
            answer = next
            launcher.launch(LOCAL_NETWORK)
            next.await()
        }
    }
}

fun Context.openAppSettings() = startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))

@Composable
private fun KeptAway() {
    val context = LocalContext.current
    if (Welcoming.kept) {
        Text("Android doesn’t let Wobbo reach your local network. If your server is there, open the settings, then Permissions, Nearby devices, and allow it.")
        Button("Open settings", Modifier.fillMaxWidth()) { context.openAppSettings() }
    }
    Welcoming.reason?.let { Small(it) }
}

@Composable
fun Welcome(canCancel: Boolean) {
    val context = LocalContext.current
    val allow = rememberLocalNetwork()
    val scope = rememberCoroutineScope()
    if (canCancel) BackHandler { Welcoming.cancel() }
    // It would cover what we find.
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Welcoming.busy) { if (Welcoming.busy) keyboard?.hide() }
    WobboTheme(dark = isDark(Device.theme), device = Device.colors) {
        Column(Modifier.fillMaxSize().background(tones.background)) {
            Box(Modifier.fillMaxWidth().height(250.dp)) {
                Landscape(hourNow(), modifier = Modifier.matchParentSize())
                Mascot(Mood.Hello, 128.dp, Modifier.align(Alignment.BottomCenter).padding(bottom = 6.dp))
                if (canCancel) Box(Modifier.statusBarsPadding()) { IconButton(Symbol.Left, "Back", color = Light.at(hourNow()).ink) { Welcoming.cancel() } }
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).imePadding().navigationBarsPadding().padding(24.dp).widthIn(max = 460.dp).align(Alignment.CenterHorizontally), Arrangement.spacedBy(14.dp)) {
                val doubtful = Welcoming.doubtful
                if (doubtful != null) return@Column Doubtful(doubtful)
                Text(if (canCancel) "Add an account" else "Welcome to Wobbo", style = type.headlineMedium)
                Text(if (Welcoming.next != null) "You opened a link to a server that you’re not signed in to here. Only continue if you know this server." else "Wobbo runs on a server of your own, or that of someone you know. Which one do you use?", color = tones.muted)
                Field(Welcoming.address, { Welcoming.address = it; Welcoming.error = ""; Welcoming.reason = null; Welcoming.kept = false }, label = "Address of the server", hint = "todo.example.com", type = KeyboardType.Uri, action = ImeAction.Go) { Welcoming.find(context, scope, allow) }
                ErrorText(Welcoming.error)
                KeptAway()
                Button("Continue", Modifier.fillMaxWidth(), Weight.Primary, enabled = Welcoming.address.isNotBlank(), busy = Welcoming.busy) { Welcoming.find(context, scope, allow) }
                Small(if (Welcoming.busy) "Looking for your server…" else "Your browser opens to sign in, and brings you back here.", Modifier.fillMaxWidth(), align = TextAlign.Center)
            }
        }
    }
}

/** Without HTTPS, others on the way can read along. */
@Composable
private fun Doubtful(found: FoundServer) {
    val context = LocalContext.current
    Text("This server isn’t secure", style = type.headlineMedium)
    Text("${found.address.substringAfter("://")} doesn’t use HTTPS. Anyone on the same network, or anywhere between here and the server, can read your password and tasks, and act as you.")
    Text("Only continue on a network that you trust, such as at home or with a VPN.", color = tones.muted)
    Button("Go back", Modifier.fillMaxWidth(), Weight.Primary) { Welcoming.doubtful = null }
    Button("Continue without security", Modifier.fillMaxWidth(), Weight.Danger) { Welcoming.open(context, found.address) }
}

/** The session ended, but everything is still here. */
@Composable
fun SignInAgain(space: Space) {
    val context = LocalContext.current
    val allow = rememberLocalNetwork()
    val scope = rememberCoroutineScope()
    val connection by space.connection.collectAsState()
    val all by context.app.accounts.all.collectAsState()
    WobboTheme(dark = isDark(Device.theme), device = Device.colors) {
        Column(Modifier.fillMaxSize().background(tones.background).systemBarsPadding().verticalScroll(rememberScrollState()).padding(24.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            Spacer(Modifier.height(30.dp))
            Mascot(Mood.Calm)
            Text("You’re signed out", style = type.headlineMedium)
            Text("${space.account.email} on ${space.account.server.substringAfter("://")}", color = tones.muted, textAlign = TextAlign.Center)
            if (connection.waiting > 0) Text("${if (connection.waiting == 1) "1 change is" else "${connection.waiting} changes are"} still on this device, and sent once you sign in again.", textAlign = TextAlign.Center)
            ErrorText(Welcoming.error)
            KeptAway()
            Button("Sign in again", Modifier.fillMaxWidth(), Weight.Primary, busy = Welcoming.busy) { Welcoming.find(context, scope, allow, space.account.server) }
            for (other in all.orEmpty()) if (other.id != space.id) Button("Use ${other.email}", Modifier.fillMaxWidth()) { scope.launch { context.app.accounts.open(other.id) } }
            Button("Use another account", Modifier.fillMaxWidth()) { Welcoming.adding = true }
            Button("Remove this account", Modifier.fillMaxWidth(), Weight.Quiet) { context.app.let { app -> app.scope.launch { app.accounts.remove(space) } } }
        }
    }
}
