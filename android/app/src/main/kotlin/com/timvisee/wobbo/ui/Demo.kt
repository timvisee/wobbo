// A demo account, which is deleted after a while and has no password.

package com.timvisee.wobbo.ui

import android.text.format.DateFormat
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.inText
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.core.localDate
import com.timvisee.wobbo.core.text
import com.timvisee.wobbo.core.timeLeft
import java.util.Date
import kotlinx.coroutines.launch
import kotlinx.serialization.json.jsonObject

/** Tells that this account doesn't stay. */
@Composable
fun DemoPill(until: Long) {
    val ui = ui
    val from = state.user?.createdAt ?: until
    val now = now()
    Row(
        Modifier.padding(horizontal = 20.dp, vertical = 6.dp).fillMaxWidth().clip(CircleShape).background(tones.soon.copy(alpha = 0.2f)).clickable { ui.demoSheet(until) }.heightIn(min = 40.dp).padding(horizontal = 14.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        // Fills up as the time passes.
        CircularProgressIndicator({ if (until > from) ((now - from).toFloat() / (until - from)).coerceIn(0f, 1f) else 1f }, Modifier.size(17.dp).clearAndSetSemantics {}, tones.soon, 2.5.dp, tones.soon.copy(alpha = 0.35f), gapSize = 0.dp)
        Text("Demo · ${timeLeft(until, now)} left", style = type.labelLarge)
    }
}

private fun Ui.demoSheet(until: Long) = sheet("This is a demo account") { close ->
    val day = inText(localDate(until), state.today)
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        Text("Try anything you like. In ${timeLeft(until, now())}, $day at ${DateFormat.getTimeFormat(context).format(Date(until))}, it’s deleted with everything in it.")
        Button("Use it on another device", Modifier.fillMaxWidth()) { close(); demoDevicesWanted = true; open("/settings/account") }
        Button("Delete now…", Modifier.fillMaxWidth(), Weight.Danger) {
            close()
            askDeleteDemo()
        }
    }
}

/** Without typing the address, as there is little to lose. */
fun Ui.askDeleteDemo() = ask("Delete this demo now?", "With everything in it, on all of your devices. This can’t be undone.", "Delete demo") { deleteDemo() }

private fun Ui.deleteDemo() {
    val app = context.app
    val email = current.user?.email ?: return
    launch { if (space.request("POST", "/me/delete", jsonOf("email" to email)) != null) app.scope.launch { app.accounts.remove(space) } }
}

/** What to enter on another device. Stands out, as it's what most people look for here. */
@Composable
fun DemoDevices(email: String) {
    val ui = ui
    var code by remember { mutableStateOf("") }
    fun create() = ui.launch { ui.space.request("POST", "/me/demo/code")?.let { code = it.jsonObject["code"].text.orEmpty() } }
    /** To point it out for a moment. */
    val glow = remember { Animatable(0f) }
    LaunchedEffect(ui.demoDevicesWanted) {
        if (!ui.demoDevicesWanted) return@LaunchedEffect
        // That is what they came for.
        if (code.isEmpty()) create()
        glow.snapTo(1f)
        glow.animateTo(0f, tween(900, 900))
        ui.demoDevicesWanted = false
    }
    @Composable
    fun Line(name: String, value: String) = Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = 6.dp), Arrangement.spacedBy(4.dp)) {
            Small(name)
            Text(value, Modifier.clip(shapes.small).background(tones.hover).padding(horizontal = 8.dp, vertical = 4.dp), fontFamily = FontFamily.Monospace, style = if (value == code) type.titleLarge else type.bodyMedium)
        }
        TextLink("Copy", about = "Copy: $name") { ui.copy(value) }
    }
    val edge = tones.accent
    Column(
        Modifier.padding(vertical = 8.dp).fillMaxWidth()
            .border(1.dp + 2.5.dp * glow.value, edge.copy(alpha = 0.35f + 0.5f * glow.value), shapes.large)
            .background(edge.copy(alpha = 0.06f + 0.1f * glow.value), shapes.large).padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
    ) {
        Part("Use this demo on another device", Symbol.Phone, "Open the address of this server there and choose “Use my demo on this device”. Then enter this.") {
            Line("Server", ui.space.account.server.substringAfter("://"))
            Line("Demo address", email)
            if (code.isNotEmpty()) {
                Line("Sign-in code", code)
                Small("It works once, for 10 minutes.")
            }
            Button(if (code.isEmpty()) "Show a code" else "New code") { create() }
        }
    }
}
