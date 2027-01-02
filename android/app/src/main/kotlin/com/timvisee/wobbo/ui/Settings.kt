// Settings. What is about this device is kept here, the rest is part of the account.

package com.timvisee.wobbo.ui

import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Density
import androidx.compose.ui.draw.rotate
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import android.provider.DocumentsContract
import androidx.compose.runtime.DisposableEffect
import android.Manifest
import android.app.AlarmManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS
import android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM
import android.provider.Settings.EXTRA_APP_PACKAGE
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.timvisee.wobbo.widget.AddWidget
import com.timvisee.wobbo.widget.ListWidget
import com.timvisee.wobbo.widget.TodayWidget
import com.timvisee.wobbo.widget.Widgets
import com.timvisee.wobbo.BuildConfig
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.notify.NotifyStatus
import com.timvisee.wobbo.notify.PushReceiver
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** What is only for this device. */
object Device {
    var theme by mutableStateOf("system")
        private set
    var colors by mutableStateOf(FromDevice.Nothing)
        private set
    /** Whether to show a preview of the appearance. */
    var showsPreview by mutableStateOf(true)
        private set

    private fun prefs(context: Context) = context.getSharedPreferences("app", Context.MODE_PRIVATE)
    fun load(context: Context) {
        theme = prefs(context).getString("theme", null) ?: "system"
        colors = FromDevice.entries.find { it.name == prefs(context).getString("colors", null) } ?: FromDevice.Nothing
        showsPreview = prefs(context).getBoolean("preview", true)
    }
    fun showPreview(context: Context, value: Boolean) {
        showsPreview = value
        prefs(context).edit().putBoolean("preview", value).apply()
    }
    fun chooseTheme(context: Context, value: String) {
        theme = value
        prefs(context).edit().putString("theme", value).apply()
        Widgets.updateSoon(context)
    }
    fun chooseColors(context: Context, value: FromDevice) {
        colors = value
        prefs(context).edit().putString("colors", value.name).apply()
        Widgets.updateSoon(context)
    }
}

class SettingsSection(val path: String, val title: String, val about: String, val icon: Symbol, val words: String = "", val feature: Feature? = null)

val SETTINGS = listOf(
    SettingsSection("/settings/appearance", "Appearance", "Theme, colors, font and spacing", Symbol.Palette, "dark light mode night theme color text size wallpaper"),
    SettingsSection("/settings/general", "General", "Date and time, start page and planning", Symbol.Settings, "week clock 24 hours goal home"),
    SettingsSection("/settings/reminders", "Reminders", "What to be reminded of, and where", Symbol.Bell, "notifications push email ntfy unifiedpush"),
    SettingsSection("/settings/features", "Features", "Turn off what you don’t use", Symbol.Toggle, "plan templates chores waiting statistics"),
    SettingsSection("/settings/labels", "Labels", "Names, colors and favorites", Symbol.Label, "tags"),
    SettingsSection("/settings/templates", "Templates", "Projects and tasks to use again", Symbol.Template, feature = Feature.Templates),
    SettingsSection("/settings/account", "Account", "Name, password and devices", Symbol.User, "email sign out two-step sessions delete security sso"),
    SettingsSection("/settings/data", "Import, export and calendar", "Move your tasks in or out", Symbol.Download, "backup csv json ics subscribe sync account"),
    SettingsSection("/settings/tips", "Tips", "Gestures, and what you can type", Symbol.Help, "help how to gestures swipe"),
    SettingsSection("/settings/about", "About", "Version, source code and problems", Symbol.Sun, "github report"),
)

@Composable
fun SettingsPage(section: String) = when (section) {
    "" -> SettingsList()
    "general" -> GeneralSettings()
    "appearance" -> AppearanceSettings()
    "reminders" -> ReminderSettings()
    "features" -> FeatureSettings()
    "labels" -> LabelSettings()
    "templates" -> TemplateSettings()
    "account" -> AccountSettings()
    "data" -> DataSettings()
    "tips" -> Tips()
    else -> About()
}

@Composable
private fun SettingsList() {
    val ui = ui
    val state = state
    PageFrame("Settings", bottom = 40.dp, refreshes = false) {
        item("list") {
            Column {
                for (section in SETTINGS) if (section.feature == null || state.uses(section.feature)) Item(section.title, section.icon, about = section.about) { ui.open(section.path) }
                Sep()
                Small("On the website", Modifier.padding(20.dp, 6.dp))
                Item("API keys and webhooks", Symbol.Key) { ui.web("/settings/api") }
                Item("Wall displays", Symbol.Computer) { ui.web("/settings/data") }
                if (state.user?.isAdmin == true) Item("Administration", Symbol.Shield) { ui.web("/admin") }
            }
        }
    }
}

@Composable
private fun GeneralSettings() = FormPage("General") {
    val ui = ui
    val state = state
    val settings = state.settings
    Part("Date and time", Symbol.Clock) {
        Select("First day of the week", listOf(0, 5, 6).map { it to DAY_NAMES[it] }, settings.weekStart) { ui.actions.updateSettings("week_start" to it) }
        Select("Time format", listOf("auto" to "Automatic", "24" to "24 hours (17:30)", "12" to "12 hours (5:30 PM)"), settings.timeFormat, about = "This device uses ${formatTime("17:30", Formatting.device12)}") { ui.actions.updateSettings("time_format" to it) }
    }
    Part("Planning", Symbol.Goal) {
        Select("Start page", listOf("today" to "Today", "upcoming" to "Upcoming", "inbox" to "Inbox"), settings.home) { ui.actions.updateSettings("home" to it) }
        if (state.uses(Feature.Statistics)) Select("Daily goal", (listOf(0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 15, 20, 25, 30) + settings.goal).distinct().sorted().map { it to if (it == 0) "No goal" else plural(it, "task") }, settings.goal, about = "Tasks to complete on a day") { ui.actions.updateSettings("goal" to it) }
        if (state.uses(Feature.Plan)) Toggle("Suggest planning my day", "On Today, until you’ve planned it", settings.planHint) { ui.actions.updateSettings("plan_hint" to it) }
    }
    Part("Projects", Symbol.List) {
        Toggle("Show the look of projects", "Their backgrounds, headers and emoji. Turn it off for a calmer view, just for you.", settings.looks) { ui.actions.updateSettings("looks" to it) }
        Select("Subtasks in lists", listOf("projects" to "Shown in projects", "shown" to "Always shown", "folded" to "Folded"), settings.subtasks, about = "Until you fold or unfold them yourself, which this device remembers") { ui.forgetFolding(false); ui.actions.updateSettings("subtasks" to it) }
        Select("Sections in lists", listOf(false to "Shown", true to "Folded"), settings.foldSections, about = "Also until you fold or unfold them yourself") { ui.forgetFolding(true); ui.actions.updateSettings("fold_sections" to it) }
        Select("Completed tasks in projects", listOf("section" to "In their section", "below" to "Below everything"), settings.completedIn, about = "Where to show them, once turned on under View") { ui.actions.updateSettings("completed_in" to it) }
    }
    // Not every home screen can do this, and then it's in its own list of widgets.
    if (Widgets.canPlace(ui.context)) Part("Widgets on your home screen", Symbol.Today) {
        for ((title, about, widget) in listOf(
            Triple("Today", "What to do today, to check off right away", TodayWidget::class.java),
            Triple("List", "A project, label or other list of your choice", ListWidget::class.java),
            Triple("Add task", "A button to add a task right away", AddWidget::class.java),
        )) Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Text(title, style = type.bodyLarge)
                Small(about)
            }
            TextLink("Add", Modifier.semantics { contentDescription = "Add the widget $title" }) { Widgets.place(ui.context, widget) }
        }
    }
}

// Appearance.

private const val ANDROID = "Color of Android"
private val HINTS = mapOf("background" to "Dialogs and lines follow it", "tasks" to "Behind each task in lists and on boards", "accent" to "Instead of the color in the settings")

/** Only what differs from the default, which is all that is stored. */
private fun clean(look: Appearance): JsonObject {
    fun colors(from: Map<String, String>, names: Map<String, String> = COLOR_NAMES) = names.keys.mapNotNull { key -> from[key]?.let { key to it } }.toMap().filter { (_, color) -> isHex(color) }.mapValues { JsonPrimitive(it.value.lowercase()) }.takeIf { it.isNotEmpty() }?.let(::JsonObject)
    fun pick(value: String?, options: Collection<String>, usual: String?) = value?.takeIf { it in options && it != usual }?.let(::JsonPrimitive)
    return JsonObject(listOf<Pair<String, JsonElement?>>(
        "light" to colors(look.light), "dark" to colors(look.dark), "signals" to colors(look.signals, SIGNAL_NAMES), "font" to pick(look.font, FONTS.keys, "system"), "size" to pick(look.size, SIZES.keys, "normal"), "corners" to pick(look.corners, CORNERS.keys, "normal"),
        "density" to pick(look.density, listOf("compact", "roomy"), null), "style" to pick(look.style, listOf("plain", "cards"), null),
    ).mapNotNull { (key, value) -> value?.let { key to it } }.toMap())
}

/** What lists look like, with made-up tasks. It can be folded to have more room for the settings. */
@Composable
private fun AppearancePreview() {
    val ui = ui
    val tones = tones
    val style = LocalStyle.current
    val shown = Device.showsPreview
    val density = LocalDensity.current
    Column(Modifier.fillMaxWidth().background(tones.hover)) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button) { Device.showPreview(ui.context, !shown) }.semantics { stateDescription = if (shown) "Shown" else "Hidden" }.heightIn(min = 44.dp).padding(horizontal = 20.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Preview", Modifier.weight(1f), tones.muted, style = type.titleSmall)
            val turned by animateFloatAsState(if (shown) 180f else 0f, label = "fold")
            Icon(Symbol.Down, tones.muted, 18.dp, modifier = Modifier.rotate(turned))
        }
        // With very large text, this would leave no room for the settings.
        AnimatedVisibility(shown) { CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.4f))) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 14.dp).widthIn(max = 480.dp).clip(shapes.large).background(tones.background).border(1.dp, tones.line, shapes.large).testTag("preview").clearAndSetSemantics {}) {
                Text("Today", Modifier.padding(start = 14.dp, top = 9.dp, bottom = 3.dp), style = type.titleLarge)
                Sample("Water the plants", "Yesterday", 2, last = false) { it.overdue }
                Sample("Book a table", formatTime("18:30"), 1, last = false) { it.today }
                Sample("Plan the garden", "Tomorrow", 3, last = true) { it.tomorrow }
                Row(Modifier.padding(top = 5.dp).fillMaxWidth().background(style.side.background).padding(vertical = 8.dp), Arrangement.SpaceEvenly) {
                    for (icon in listOf(Symbol.Today, Symbol.Upcoming, Symbol.Search, Symbol.Menu)) Icon(icon, if (icon == Symbol.Today) style.side.accent else style.side.muted, 19.dp)
                }
            }
        } }
        Line()
    }
}

/** Like a row in a list, which can't be used. */
@Composable
private fun Sample(name: String, date: String, priority: Int, last: Boolean, color: (Tones) -> Color) {
    val style = LocalStyle.current
    val own = style.tasks
    val page = tones
    val tones = own ?: page
    val framed = own != null || style.taskStyle == "cards"
    Box(if (framed) Modifier.padding(horizontal = 10.dp, vertical = 2.dp) else Modifier) {
        Row(
            (if (framed) Modifier.clip(shapes.medium).background(if (own != null) tones.background else tones.raised).border(1.dp, tones.line, shapes.medium) else Modifier).fillMaxWidth().padding(horizontal = if (framed) 10.dp else 14.dp, vertical = (style.rowPadding - 3).dp),
            Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
        ) {
            Box(Modifier.size(18.dp).background(tones.priority(priority).copy(0.13f), CircleShape).border(2.dp, tones.priority(priority), CircleShape))
            Text(name, Modifier.weight(1f), tones.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(date, color = color(tones), style = type.bodySmall, maxLines = 1)
        }
        if (!framed && !last && style.taskStyle == null) Line(Modifier.align(Alignment.BottomCenter).padding(start = 42.dp))
    }
}

/** Without much height, such as on its side, it goes along with the settings. */
@Composable
private fun AppearanceSettings() = AppearanceForm(LocalConfiguration.current.screenHeightDp >= 480)

@Composable
private fun AppearanceForm(isPinned: Boolean) = FormPage("Appearance", pinned = if (isPinned) ({ AppearancePreview() }) else null) {
    if (!isPinned) Box(Modifier.clip(shapes.large)) { AppearancePreview() }
    val ui = ui
    val state = state
    val tones = tones
    val look = state.settings.look ?: Appearance()
    val dark = tones.dark
    var history by remember { mutableStateOf<List<JsonObject>>(emptyList()) }
    val saved = clean(look)
    fun save(next: Appearance) {
        val input = clean(next)
        if (input == saved) return
        history = history + saved
        ui.actions.updateSettings("look" to input)
    }
    Part("Theme", about = "Only on this device") {
        Choices(listOf("system" to "Automatic", "light" to "Light", "dark" to "Dark"), Device.theme) { Device.chooseTheme(ui.context, it) }
    }
    val fromDevice = hasDeviceColors && Device.colors != FromDevice.Nothing
    Part("Color", about = if (fromDevice) "The color of Android, only on this device" else if (look.light["accent"] != null || look.dark["accent"] != null) "Your own accent below goes before this one" else "On all of your devices") {
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            @Composable
            fun Swatch(title: String, color: Color, chosen: Boolean, onClick: () -> Unit) = Box(Modifier.size(42.dp).clip(CircleShape).background(color).selectable(chosen, role = Role.RadioButton, onClick = onClick).semantics { contentDescription = title }, Alignment.Center) {
                val ink = if (dark) Color.Black else Color.White
                if (chosen) Icon(Symbol.Check, ink) else if (title == ANDROID) Icon(Symbol.Phone, ink, 19.dp)
            }
            if (hasDeviceColors) Swatch(ANDROID, deviceAccent(dark), fromDevice) { if (!fromDevice) Device.chooseColors(ui.context, FromDevice.Accent) }
            for ((name, title) in ACCENTS) Swatch(title, accentColor(name, dark).toColor(), !fromDevice && state.accent == name) {
                Device.chooseColors(ui.context, FromDevice.Nothing)
                if (state.accent != name) ui.actions.updateSettings("accent" to name)
            }
        }
        if (fromDevice) Toggle("Backgrounds too", "Instead of the background and other colors below", Device.colors == FromDevice.Everything) { Device.chooseColors(ui.context, if (it) FromDevice.Everything else FromDevice.Accent) }
    }
    Part("Ready-made looks") {
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(9.dp)) {
            for ((name, preset) in PRESETS) {
                val palette = remember(preset, dark, state.accent) { palettes(preset, dark, state.accent) }
                Row(Modifier.clip(shapes.medium).background(palette.page.background.toColor()).border(if (clean(preset) == saved) 2.5.dp else 1.dp, if (clean(preset) == saved) tones.accent else tones.line, shapes.medium).selectable(clean(preset) == saved, role = Role.RadioButton) { save(preset) }.padding(14.dp, 13.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
                    Dot(palette.page.accent.toColor(), 13.dp)
                    Text(name, color = palette.page.text.toColor(), fontFamily = fontNamed(preset.font))
                }
            }
        }
    }
    val mode = if (dark) "dark" else "light"
    Part("Your own colors", about = "For $mode mode. The other mode follows these, unless you choose its own.") {
        val shown = palettes(look, dark, state.accent)
        for ((key, title) in COLOR_NAMES) {
            val own = if (dark) look.dark else look.light
            val other = if (dark) look.light else look.dark
            val color = when (key) { "background" -> shown.page.background; "sidebar" -> shown.side.background; "tasks" -> (shown.tasks ?: shown.page).background; "text" -> shown.page.text; else -> shown.page.accent }
            fun with(value: String?): Appearance = if (value == null) look.copy(light = look.light - key, dark = look.dark - key) else if (dark) look.copy(dark = look.dark + (key to value)) else look.copy(light = look.light + (key to value))
            Row(Modifier.fillMaxWidth().clip(shapes.small).clickable { ui.pickColor(title, own[key] ?: color) { save(with(it)) } }.heightIn(min = 50.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(title, style = type.bodyLarge)
                    val hint = if (key !in own && key in other) "Follows ${if (dark) "light" else "dark"} mode" else HINTS[key]
                    if (hint != null) Small(hint)
                }
                if (key in own || key in other) TextLink("Back to normal") { save(with(null)) }
                Box(Modifier.size(34.dp).clip(CircleShape).background(color.toColor()).border(1.dp, tones.line, CircleShape))
            }
        }
        for ((key, least) in listOf("text" to 4.5, "accent" to 3.0)) {
            val chosen = colorsFor(look, dark)[key] ?: continue
            if (contrast(chosen, shown.page.background) >= least) continue
            Small("This $key color is hard to read on this background, so it may show in a clearer shade.", color = tones.soon)
            TextLink("Use a clearer shade") { readable(chosen, shown.page.background, 4.5).let { save(if (dark) look.copy(dark = look.dark + (key to it)) else look.copy(light = look.light + (key to it))) } }
        }
    }
    Part("Priorities and dates", about = "The same in light and dark mode, in a shade that is easy to read") {
        fun shown(signals: Map<String, String>) = palettes(look.copy(signals = signals), dark, state.accent).page.let { linkedMapOf("p1" to it.p1, "p2" to it.p2, "p3" to it.p3, "overdue" to it.overdue, "today" to it.today, "tomorrow" to it.tomorrow) }
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(9.dp)) {
            for ((name, signals) in mapOf("Normal" to emptyMap<String, String>()) + SIGNAL_SETS) {
                val chosen = look.signals == signals
                Column(Modifier.clip(shapes.medium).background(if (chosen) tones.accentSoft else tones.raised).border(if (chosen) 2.5.dp else 1.dp, if (chosen) tones.accent else tones.line, shapes.medium).selectable(chosen, role = Role.RadioButton) { save(look.copy(signals = signals)) }.padding(13.dp, 11.dp), Arrangement.spacedBy(7.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) { for (color in shown(signals).values) Dot(color.toColor(), 12.dp) }
                    Text(name)
                }
            }
        }
        val now = shown(look.signals)
        for ((key, title) in SIGNAL_NAMES) Row(Modifier.fillMaxWidth().clip(shapes.small).clickable { ui.pickColor(title, now.getValue(key)) { save(look.copy(signals = look.signals + (key to it))) } }.heightIn(min = 46.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Icon(if (key.startsWith("p")) Symbol.Flag else Symbol.Calendar, now.getValue(key).toColor(), 19.dp)
            Text(title, Modifier.weight(1f), style = type.bodyLarge)
            if (key in look.signals) TextLink("Back to normal") { save(look.copy(signals = look.signals - key)) }
            Box(Modifier.size(30.dp).clip(CircleShape).background(now.getValue(key).toColor()).border(1.dp, tones.line, CircleShape))
        }
    }
    Part("Text") {
        for ((name, title) in FONTS) Row(Modifier.fillMaxWidth().clip(shapes.small).selectable((look.font ?: "system") == name, role = Role.RadioButton) { save(look.copy(font = name)) }.heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), fontFamily = fontNamed(name), style = type.bodyLarge)
            if ((look.font ?: "system") == name) Icon(Symbol.Check, tones.accent)
        }
        Select("Text size", SIZES.keys.map { it to it.replaceFirstChar(Char::uppercase) }, look.size ?: "normal", about = "On top of the size that this device uses") { save(look.copy(size = it)) }
    }
    Part("Tasks in lists") { Choices(listOf(null to "Lines", "plain" to "Plain", "cards" to "Cards"), look.style) { save(look.copy(style = it)) } }
    Part("Spacing") { Choices(listOf("compact" to "Compact", null to "Normal", "roomy" to "Roomy"), look.density) { save(look.copy(density = it)) } }
    Part("Corners") { Choices(listOf("square" to "Square", null to "Normal", "round" to "Round"), look.corners) { save(look.copy(corners = it)) } }
    Part("Share this look", about = "Copy it as text, or paste that of someone else") {
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button("Copy", icon = Symbol.Copy, enabled = saved.isNotEmpty()) { ui.copy(saved.toString()) }
            Button("Paste…") {
                ui.editText("Paste a look", "") { text ->
                    val next = runCatching { json.decodeFromString(Appearance.serializer(), text) }.getOrNull()?.takeIf { clean(it).isNotEmpty() }
                    if (next != null) save(next) else ui.space.tell("That isn’t the text of a look", error = true)
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button("Undo", enabled = history.isNotEmpty()) {
                ui.actions.updateSettings("look" to history.last())
                history = history.dropLast(1)
            }
            Button("Everything back to normal", enabled = saved.isNotEmpty()) { save(Appearance()) }
        }
    }
}

private fun Ui.pickColor(title: String, value: String, done: (String) -> Unit) = sheet(title) { close ->
    val hsv = remember { FloatArray(3).also { android.graphics.Color.colorToHSV(android.graphics.Color.parseColor(value), it) } }
    var hue by remember { mutableFloatStateOf(hsv[0]) }
    var strength by remember { mutableFloatStateOf(hsv[1]) }
    var light by remember { mutableFloatStateOf(hsv[2]) }
    var typed by remember { mutableStateOf<String?>(null) }
    val color = "#%06x".format(android.graphics.Color.HSVToColor(floatArrayOf(hue, strength, light)) and 0xFFFFFF)
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(6.dp)) {
        Box(Modifier.fillMaxWidth().height(64.dp).clip(shapes.large).background(color.toColor()).border(1.dp, tones.line, shapes.large))
        for ((name, range) in listOf("Hue" to 360f, "Strength" to 1f, "Lightness" to 1f)) {
            Small(name)
            Slider(when (name) { "Hue" -> hue; "Strength" -> strength; else -> light }, {
                typed = null
                when (name) { "Hue" -> hue = it; "Strength" -> strength = it; else -> light = it }
            }, Modifier.semantics { contentDescription = name }, valueRange = 0f..range)
        }
        Field(typed ?: color, { text ->
            typed = text
            val hex = if (text.startsWith("#")) text else "#$text"
            if (isHex(hex)) FloatArray(3).also { android.graphics.Color.colorToHSV(android.graphics.Color.parseColor(hex), it) }.let { (h, s, v) -> hue = h; strength = s; light = v }
        }, label = "Code", max = 7, sentences = false)
        Button("Use this color", Modifier.fillMaxWidth().padding(top = 8.dp), Weight.Primary) { close(); done(color) }
    }
}

// Reminders.

private val BEFORE = listOf(0 to "At the time", 10 to "10 minutes before", 30 to "30 minutes before", 60 to "An hour before", 120 to "2 hours before", 1440 to "A day before")

@Composable
private fun ReminderSettings() = FormPage("Reminders") {
    val ui = ui
    val state = state
    val settings = state.settings
    val app = ui.context.app
    val notifier = app.notifier
    var times by remember { mutableIntStateOf(0) }
    // Permissions are changed outside of the app.
    LifecycleResumeEffect(Unit) {
        times++
        onPauseOrDispose { }
    }
    val status = remote("/me/notifications", NotifyStatus.serializer())
    val on = remember(times) { notifier.isOn(ui.space.id) }
    val permitted = remember(times) { notifier.isAllowed }
    val pushed = remember(times, status.value) { notifier.isPushed(ui.space.id) }
    val distributors = remember(times) { PushReceiver.distributors(ui.context) }
    var testing by remember { mutableStateOf(false) }

    fun usePush() {
        val choices = PushReceiver.distributors(ui.context)
        fun start(name: String) = ui.launch {
            if (!PushReceiver.start(ui.context, ui.space, name)) return@launch ui.space.tell("Your server can’t send notifications right now", error = true)
            // The address arrives a moment later.
            repeat(6) {
                kotlinx.coroutines.delay(1000)
                times++
            }
            if (!notifier.isPushed(ui.space.id)) ui.space.tell("${appName(ui.context, name)} didn’t set that up. Open it to see whether it works, and try again", error = true)
            status.reload()
        }
        if (choices.size == 1) start(choices[0]) else if (choices.isNotEmpty()) ui.sheet("Get them through") { close -> for (name in choices) Item(appName(ui.context, name)) { close(); start(name) } }
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        times++
        if (allowed) usePush() else ui.tell("Notifications are turned off for Wobbo", "Open settings") { ui.context.startActivity(Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, ui.context.packageName)) }
    }
    fun test(channel: String) {
        testing = true
        ui.launch {
            val result = ui.space.request("POST", "/me/notifications/$channel/test") as? JsonObject
            testing = false
            if (result == null) return@launch
            val problem = result["error"].text
            if (problem != null) ui.space.tell("That didn’t work. $problem", error = true) else ui.tell("Sent, it should arrive any moment")
            status.reload()
        }
    }

    Part("Where", Symbol.Bell) {
        Toggle("On this device", when {
            !on -> "Notifications on this phone"
            !permitted -> "Android doesn’t let Wobbo show notifications yet"
            pushed -> "Reminders work offline, the rest arrives right away"
            else -> "Reminders work offline. The rest is checked about every 15 minutes"
        }, on && permitted) { value ->
            notifier.setOn(ui.space.id, value)
            times++
            if (!value) {
                PushReceiver.stop(ui.context, ui.space.id)
                ui.ask("DELETE", "/me/notifications/push", refused = {})
            } else if (Build.VERSION.SDK_INT >= 33 && ui.context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) ask.launch(Manifest.permission.POST_NOTIFICATIONS)
            else if (!notifier.isAllowed) ui.context.startActivity(Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, ui.context.packageName))
            else usePush()
        }
        if (on && permitted) {
            val alarms = ui.context.getSystemService(AlarmManager::class.java)
            if (Build.VERSION.SDK_INT >= 31 && remember(times) { !alarms.canScheduleExactAlarms() }) Row(verticalAlignment = Alignment.CenterVertically) {
                Small("Reminders can be up to an hour late, as Android doesn’t let Wobbo use exact times yet.", Modifier.weight(1f))
                TextLink("Allow", about = "Allow exact times") { runCatching { ui.context.startActivity(Intent(ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:${ui.context.packageName}"))) } }
            }
            if (pushed) {
                val problem = status.value?.pushProblem
                if (problem != null) ErrorText("The last one didn’t arrive. $problem.")
                TextLink(if (testing) "Sending…" else "Send a test") { if (!testing) test("push") }
            } else if (status.value?.allowed != false) {
                if (distributors.isEmpty()) {
                    Small("To get comments and assigned tasks right away, install an app that passes on notifications, such as ntfy. Then turn it on here.")
                    TextLink("How that works") { ui.link("https://unifiedpush.org/users/intro/") }
                } else TextLink("Get the rest right away too") { usePush() }
            } else Small("This server sends nothing itself.")
        }
        val email = status.value?.email
        if (email != null) {
            Toggle("By email", "To ${email.address}", email.on) { value -> ui.ask(if (value) "PUT" else "DELETE", "/me/notifications/email") { status.reload() } }
            if (email.problem != null) ErrorText("The last one didn’t arrive. ${email.problem}.")
        }
        if (status.value?.allowed == true && state.user?.demoUntil == null) {
            val ntfy = status.value.ntfy
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("With an ntfy topic", style = type.bodyLarge)
                    Small(ntfy?.url ?: "For other devices, such as a computer")
                    if (ntfy?.problem != null) ErrorText("The last one didn’t arrive. ${ntfy.problem}.")
                }
                if (ntfy != null) TextLink("Test", about = "Test the ntfy topic") { test("ntfy") }
                TextLink(if (ntfy != null) "Change" else "Set up", about = if (ntfy != null) "Change the ntfy topic" else "Set up an ntfy topic") { ui.setUpNtfy(status.value, status.reload) }
            }
        }
        ErrorText(status.error)
    }
    val sent = pushed || status.value?.ntfy != null || status.value?.email?.on == true || (on && permitted)
    if (sent) Part("Tell me when", Symbol.Clock) {
        Toggle("A task is due", "For tasks with a time", settings.notifyDue) { ui.actions.updateSettings("notify_due" to it) }
        if (settings.notifyDue) Select("When to remind", BEFORE, settings.notifyBefore) { ui.actions.updateSettings("notify_before" to it) }
        Toggle("My day starts", "What is due today and overdue, if there is anything", settings.notifyOverview) { ui.actions.updateSettings("notify_overview" to it) }
        if (settings.notifyOverview) TimeRow(settings.notifyOverviewAt, "Time of the overview", false) { if (it != null) ui.actions.updateSettings("notify_overview_at" to it) }
        Toggle("Someone assigns a task to me", "Also when it’s your turn, or when someone adds you to a project or makes you its owner", settings.notifyAssigned) { ui.actions.updateSettings("notify_assigned" to it) }
        Toggle("Someone comments on my tasks", "Those that are assigned to you, or that you added", settings.notifyComments) { ui.actions.updateSettings("notify_comments" to it) }
        Small("These are the same for all of your devices.")
    }
}

private fun appName(context: Context, name: String) = runCatching { context.packageManager.run { getApplicationLabel(getApplicationInfo(name, 0)).toString() } }.getOrDefault(name)

private fun Ui.setUpNtfy(status: NotifyStatus, done: () -> Unit) = sheet("Notifications with ntfy") { close ->
    val current = status.ntfy
    var url by remember { mutableStateOf(current?.url.orEmpty()) }
    var token by remember { mutableStateOf("") }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(11.dp)) {
        Field(url, { url = it }, label = "Topic address", hint = "https://ntfy.sh/a-name-that-nobody-guesses", type = KeyboardType.Uri)
        Small("Subscribe to the same topic in the ntfy app. Without a token, anyone who knows its name can read along.${if (status.local) "" else " The address has to be public."}")
        Field(token, { token = it }, label = "Access token", hint = if (current?.hasToken == true) "Unchanged" else "Optional", max = 500, sentences = false)
        Button("Save", Modifier.fillMaxWidth(), Weight.Primary, enabled = url.isNotBlank()) { ask("PUT", "/me/notifications/ntfy", jsonOf("url" to url.trim()) + if (token.isNotBlank()) jsonOf("token" to token.trim()) else JsonObject(emptyMap())) { close(); done() } }
        if (current != null) Button("Stop using ntfy", Modifier.fillMaxWidth(), Weight.Quiet) { ask("DELETE", "/me/notifications/ntfy") { close(); done() } }
    }
}

@Composable
private fun FeatureSettings() = FormPage("Features") {
    val ui = ui
    val state = state
    Text("Turn off what you don’t use. This is just for you, and you can turn it on again at any time.", color = tones.muted)
    /** What is left of a feature that is off, so that it's no surprise. */
    fun left(feature: Feature): String {
        val count = when (feature) {
            Feature.Templates -> return state.data.templates.size.let { if (it > 0) " Your ${if (it == 1) "template is" else "$it templates are"} kept." else "" }
            Feature.Statistics -> return " What you complete still counts, for when you turn it on again."
            Feature.Waiting -> state.waitingTasks.size
            Feature.Chores -> state.open.count { it.isFlexible || turnsOf(it, state.membersOf(it.projectId)).isNotEmpty() }
            Feature.Plan -> 0
        }
        return if (count == 0) "" else if (count == 1) " 1 task still uses this, and keeps working." else " $count tasks still use this, and keep working."
    }
    for (feature in Feature.entries) Toggle(feature.title, feature.about + "." + if (state.uses(feature)) "" else left(feature), state.uses(feature)) { ui.actions.updateSettings(feature.key to it) }
}

@Composable
private fun LabelSettings() = FormPage("Labels", { val ui = ui; IconButton(Symbol.Plus, "New label") { ui.editLabel() } }) {
    val ui = ui
    val state = state
    val counts = remember(state) { state.open.flatMap { it.labels }.groupingBy { it }.eachCount() }
    Text("Add a label to a task by typing @name. Colors and favorites are just for you.", color = tones.muted)
    for (name in state.labels) Row(Modifier.fillMaxWidth().clip(shapes.small).clickable { ui.editLabel(name) }.heightIn(min = 48.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Icon(Symbol.Label, labelColor(name))
        Text(name, Modifier.weight(1f), style = type.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (state.label(name)?.favorite == true) Icon(Symbol.Star, tones.muted, 16.dp, true)
        Small("${counts[name] ?: 0} open")
    }
}

@Composable
private fun TemplateSettings() = FormPage("Templates") {
    val ui = ui
    val state = state
    Text("Projects and tasks to use again, such as a packing list. Choose “Save as template” in the menu of a project or task to make one. They are just for you.", color = tones.muted)
    @Composable
    fun Row(template: Template) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Dot(colorNamed(template.data.color))
        Column(Modifier.weight(1f).padding(vertical = 7.dp)) {
            Text(template.name, style = type.bodyLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Small(describe(template.data))
        }
        TextLink("Use", about = "Use ${template.name}") { ui.useTemplate(template) }
        if (template.id.isNotEmpty()) IconButton(Symbol.More, "Actions for ${template.name}") {
            ui.sheet(template.name) { close ->
                Item("Edit", Symbol.Edit, about = "Opens it as a project, to change it like any other") { close(); ui.editTemplate(template) }
                Item("Rename", Symbol.Template) { close(); ui.askName("Rename template", template.name) { ui.actions.saveTemplate(it, template.data, template.id) } }
                Item("Delete", Symbol.Trash, danger = true) { close(); ui.ask("Delete the template ${quoted(template.name)}?", "Projects made from it stay.", "Delete template") { ui.actions.deleteTemplate(template) } }
            }
        }
    }
    for (template in state.data.templates) Row(template)
    Part("Examples", about = "To get you started. Make a project from one, change it, and save it as a template of your own.") { for (template in EXAMPLES) Row(template) }
}

// The account.

@Serializable
private data class Session(val id: String, val userAgent: String = "", val createdAt: Long = 0, val lastUsedAt: Long = 0, val current: Boolean = false)
private val sessions = ListSerializer(Session.serializer())

@Composable
private fun AccountSettings() = FormPage("Account") {
    val ui = ui
    val state = state
    val user = state.user ?: return@FormPage
    val auth = remote("/auth", AuthInfo.serializer()).value
    /** How many were chosen, as that signs out others. */
    var passwords by remember { mutableIntStateOf(0) }
    Row(Modifier.padding(vertical = 8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Avatar(user.id, user.name, 48.dp)
        Column {
            Text(user.name, style = type.titleMedium)
            Small("${user.email}${if (user.isAdmin) ", administrator" else ""}")
        }
    }
    if (user.demoUntil != null) DemoDevices(user.email)
    @Composable
    fun Row(title: String, about: String, button: String, danger: Boolean = false, onClick: () -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(title, style = type.bodyLarge)
            Small(about)
        }
        TextLink(button, about = if (button == title) null else "$button: $title", color = if (danger) tones.danger else tones.accent, onClick = onClick)
    }
    Row("Name", "Shown to people you share projects with", "Change") { ui.askName("Name", user.name) { name -> ui.ask("PATCH", "/me", jsonOf("name" to name)) { ui.tell("Name saved") } } }
    if (auth?.passwordLogin == true && user.demoUntil == null) {
        if (user.hasPassword) Row("Email address", "You sign in with it, and others use it to share projects with you", "Change") { ui.changeEmail(user.email) }
        Row("Password", if (user.hasPassword) "Choose a new one when someone may know it" else "Choose one to sign in without single sign-on too", if (user.hasPassword) "Change" else "Choose") { ui.changePassword(user.hasPassword) { passwords++ } }
        if (user.hasPassword) TwoStep(user.twoStep)
    }
    // That has to end up in the browser anyway.
    if (auth?.sso != null && user.demoUntil == null) Row("Single sign-on", if (user.hasSso) "Your account is connected to ${auth.sso}" else "Connect your account to sign in with ${auth.sso}", "On the website") { ui.web("/settings/account") }

    Part("Devices", Symbol.Devices, "Everywhere you are signed in. Don’t recognize one? Sign it out${if (user.demoUntil == null) ", and choose a new password" else ""}.") {
        val list = remote("/me/sessions", sessions)
        LaunchedEffect(passwords) { if (passwords > 0) list.reload() }
        ErrorText(list.error)
        for (session in list.value.orEmpty()) {
            val (name, mobile) = describeDevice(session.userAgent)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(if (mobile) Symbol.Phone else Symbol.Computer, tones.muted)
                Column(Modifier.weight(1f).padding(vertical = 7.dp)) {
                    Text(name)
                    Small("${if (session.current) "This device" else if (now() - session.lastUsedAt < 300_000) "Active now" else "Last active ${ago(session.lastUsedAt, now(), state.today)}"} · Signed in ${inText(localDate(session.createdAt), state.today)}")
                }
                if (!session.current) TextLink("Sign out", about = "Sign out $name") { ui.ask("DELETE", "/me/sessions/${session.id}") { ui.tell("$name is signed out"); list.reload() } }
            }
        }
        if ((list.value?.size ?: 0) > 2) Button("Sign out all other devices") { ui.ask("DELETE", "/me/sessions") { ui.tell("Other devices are signed out"); list.reload() } }
    }
    Part("Leave") {
        Row("Sign out", "On this device only", "Sign out") { ui.askSignOut() }
        Row("Delete account", if (user.demoUntil == null) "For good, with everything that only you use" else "For good, with everything in it", "Delete…", true) { if (user.demoUntil == null) ui.deleteAccount() else ui.askDeleteDemo() }
    }
}

private val BROWSERS = listOf("Edg(e|A|iOS)?/" to "Edge", "OPR/|Opera" to "Opera", "Vivaldi/" to "Vivaldi", "SamsungBrowser/" to "Samsung Internet", "Firefox/|FxiOS/" to "Firefox", "Chrome/|CriOS/|Chromium/" to "Chrome", "Safari/" to "Safari")
private val SYSTEMS = listOf("iPhone|iPod" to "iPhone", "iPad" to "iPad", "Android" to "Android", "Windows" to "Windows", "Mac OS X|Macintosh" to "Mac", "CrOS" to "ChromeOS", "Linux|X11" to "Linux")

/** The name of a device, and whether it's one to carry around. See `web/src/lib/device.ts`. */
fun describeDevice(agent: String): Pair<String, Boolean> {
    Regex("""^Wobbo/\S+ \(Android [^;)]*; ([^)]+)\)""").find(agent)?.let { return "Wobbo app on ${it.groupValues[1]}" to true }
    fun find(list: List<Pair<String, String>>) = list.find { Regex(it.first).containsMatchIn(agent) }?.second
    val browser = find(BROWSERS)
    val system = find(SYSTEMS)
    return (listOfNotNull(browser, system).joinToString(" on ").ifEmpty { agent.split('/', ' ')[0].ifEmpty { "Unknown device" } }) to (system in listOf("iPhone", "iPad", "Android"))
}

private fun Ui.changeEmail(current: String) = sheet("Email address") { close ->
    var email by remember { mutableStateOf(current) }
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        Field(email, { email = it; error = "" }, label = "Email address", type = KeyboardType.Email)
        Field(password, { password = it; error = "" }, label = "Your password, to confirm", secret = true)
        ErrorText(error)
        Button("Save email address", Modifier.fillMaxWidth(), Weight.Primary, enabled = email.trim() != current && password.isNotEmpty()) {
            error = ""
            ask("POST", "/me/email", jsonOf("email" to email.trim(), "password" to password), { error = it }) { close(); tell(if ((it["confirm"] as? kotlinx.serialization.json.JsonPrimitive)?.content == "true") "Open the link that was sent to ${email.trim()} to confirm it" else "Email address saved") }
        }
    }
}

private fun Ui.changePassword(has: Boolean, done: () -> Unit) = sheet("Password") { close ->
    var current by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    var revoke by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        Text("Saving a new password signs out your other devices.", color = tones.muted)
        if (has) Field(current, { current = it }, label = "Current password", secret = true)
        Field(password, { password = it }, label = "New password", secret = true, max = 256)
        Small("A few random words work well, like “lamp tulip orbit”.")
        Field(again, { again = it }, label = "New password, again", secret = true, max = 256)
        Toggle("Someone else got into my account", if (revoke) "Also turns off what they could still use: API keys and webhooks, guest links, invites and wall displays, the calendar link, syncing and ntfy. You can set it up again later." else "Also close every other way in", checked = revoke) { revoke = it }
        ErrorText(if (again.isNotEmpty() && again.length >= password.length && again != password) "These are not the same" else error)
        Button("Save password", Modifier.fillMaxWidth(), Weight.Primary, enabled = password.isNotEmpty() && again == password && (!has || current.isNotEmpty())) {
            error = ""
            ask("POST", "/me/password", jsonOf("current" to current, "password" to password, "revoke_keys" to revoke), { error = it }) { close(); done(); tell("Password saved, other devices are signed out") }
        }
    }
}

@Serializable
private data class CodesLeft(val codesLeft: Int = 0)

@Composable
private fun TwoStep(on: Boolean) {
    val ui = ui
    val left = if (on) remote("/me/two-step", CodesLeft.serializer()) else null
    Text("Two-step sign-in", Modifier.padding(top = 8.dp), style = type.bodyLarge)
    Small(if (on) "On. After your password, signing in takes a code from your authenticator app." else "Also ask for a code from an app when you sign in with your password. Then knowing your password isn’t enough.")
    left?.value?.codesLeft?.let { if (it < 3) Small("${if (it > 0) "${plural(it, "backup code")} left." else "You have no backup codes left."} Create new ones, or you can’t get in without your phone.", color = tones.soon) }
    if (!on) TextLink("Set up") { ui.setUpTwoStep() }
    else Row {
        TextLink("New backup codes") { ui.confirmTwoStep("New backup codes", "Your current backup codes stop working.", "Create new codes", "/me/two-step/codes") { ui.showCodes(it); left?.reload?.invoke() } }
        TextLink("Turn off") { ui.confirmTwoStep("Turn off two-step sign-in?", "From then on your password is enough to sign in.", "Turn off", "/me/two-step/off") { ui.tell("Two-step sign-in is off") } }
    }
}

private fun Ui.confirmTwoStep(title: String, text: String, button: String, path: String, done: (List<String>) -> Unit) = sheet(title) { close ->
    var password by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        Text(text, color = tones.muted)
        Field(password, { password = it }, label = "Your password, to confirm", secret = true)
        Field(code, { code = it }, label = "Code from your app, or a backup code", max = 20, sentences = false)
        ErrorText(error)
        Button(button, Modifier.fillMaxWidth(), Weight.Primary, enabled = password.isNotEmpty() && code.isNotBlank()) {
            error = ""
            ask("POST", path, jsonOf("password" to password, "code" to code.trim()), { error = it }) { result -> close(); done(codesIn(result)) }
        }
    }
}
private fun codesIn(result: JsonObject) = (result["codes"] as? JsonArray)?.mapNotNull { it.text }.orEmpty()

private fun Ui.showCodes(codes: List<String>, button: String = "Done", next: () -> Unit = {}) {
    var saved = false
    sheet("Backup codes", full = true) { close -> Codes(codes, button) { saved = true; close(); next() } }
    onSheetClosed {
        // The ones from before don't work anymore, so these can't be lost by swiping them away.
        if (!saved) {
            showCodes(codes, button, next)
            tell("Save these codes first. The ones from before don’t work anymore.")
        }
    }
}

@Composable
private fun Codes(codes: List<String>, button: String, done: () -> Unit) {
    val ui = ui
    var saved by remember { mutableStateOf(false) }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        Text("Without your authenticator app you can only sign in with one of these codes. Each works once. Save them in a password manager, they aren’t shown again.")
        Column(Modifier.fillMaxWidth().clip(shapes.medium).background(tones.hover).padding(14.dp)) { for (row in codes.chunked(2)) Text(row.joinToString("   "), fontFamily = FontFamily.Monospace) }
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button("Copy", icon = Symbol.Copy) { ui.copy(codes.joinToString("\n"), "Backup codes copied") }
            Button("Share", icon = Symbol.Share) { ui.share(codes.joinToString("\n")) }
        }
        Toggle("I saved these codes", checked = saved) { saved = it }
        Button(button, Modifier.fillMaxWidth(), Weight.Primary, enabled = saved, onClick = done)
    }
}

private fun Ui.setUpTwoStep() = sheet("Set up two-step sign-in", full = true) { close ->
    var step by remember { mutableStateOf("confirm") }
    var password by remember { mutableStateOf("") }
    var secret by remember { mutableStateOf("") }
    var codes by remember { mutableStateOf<List<String>>(emptyList()) }
    var code by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    val state = state
    if (step == "save") return@sheet Codes(codes, "Continue") { step = "try" }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        when (step) {
            "confirm" -> {
                Text("You need an authenticator app, or a password manager that has one.", color = tones.muted)
                Field(password, { password = it }, label = "Your password, to confirm", secret = true)
                Button("Continue", Modifier.fillMaxWidth(), Weight.Primary, enabled = password.isNotEmpty()) {
                    error = ""
                    ask("POST", "/me/two-step", jsonOf("password" to password), { error = it }) { result ->
                        secret = result["secret"].text.orEmpty()
                        codes = codesIn(result)
                        password = ""
                        step = "scan"
                    }
                }
            }
            "scan" -> {
                Text("Add Wobbo to your authenticator app, or copy this key into it.")
                Text(secret, Modifier.fillMaxWidth().clip(shapes.medium).background(tones.hover).clickable { copy(secret, "Key copied") }.padding(14.dp), fontFamily = FontFamily.Monospace)
                Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                    Button("Open my app") {
                        val name = Uri.encode(state.data.server.name)
                        link("otpauth://totp/$name:${Uri.encode(state.user?.email)}?secret=$secret&issuer=$name")
                    }
                    Button("Copy key", icon = Symbol.Copy) { copy(secret, "Key copied") }
                }
                Button("Continue", Modifier.fillMaxWidth(), Weight.Primary) { step = "save" }
            }
            else -> {
                Text("Enter the code that your app shows now, to check that it works.")
                Field(code, { code = it }, label = "Code", max = 9, type = KeyboardType.Number)
                Button("Turn on", Modifier.fillMaxWidth(), Weight.Primary, enabled = code.isNotBlank()) {
                    error = ""
                    ask("PUT", "/me/two-step", jsonOf("code" to code.trim()), { error = it }) { close(); tell("Two-step sign-in is on") }
                }
            }
        }
        ErrorText(error)
    }
}

@Serializable
private data class Leaving(val lastAdmin: Boolean = false, val needsPassword: Boolean = true, val projects: Int = 0, val openTasks: Int = 0, val passedOn: List<Passed> = emptyList()) {
    @Serializable
    data class Passed(val name: String = "", val to: String = "")
}

private fun Ui.deleteAccount() = sheet("Delete your account?", full = true) { close ->
    val state = state
    val loaded = remote("/me/delete", Leaving.serializer())
    var typed by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    val email = state.user?.email.orEmpty()
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(12.dp)) {
        ErrorText(loaded.error)
        val preview = loaded.value ?: return@Column if (loaded.error.isEmpty()) Loading() else Unit
        if (preview.lastAdmin) {
            Text("You are the only administrator, so nobody could look after this server anymore. Make someone else administrator first.")
            Button("Go to people", kind = Weight.Primary) { close(); web("/admin/people") }
            return@Column
        }
        Text("Your inbox${if (preview.projects > 0) " and ${plural(preview.projects, "project")} that only you use" else ""} will be gone${if (preview.openTasks > 0) ", with ${plural(preview.openTasks, "open task")} and everything you completed there" else ", with everything you completed there"}.")
        if (preview.passedOn.isNotEmpty()) Text("Projects that you share go to someone else in them:\n" + preview.passedOn.joinToString("\n") { "• ${it.name} to ${it.to}" })
        Text("Links, displays, API keys and webhooks that you made stop working. This can’t be undone.")
        Field(typed, { typed = it; error = "" }, label = if (preview.needsPassword) "Your password, to confirm" else "Type $email to confirm", secret = preview.needsPassword, type = KeyboardType.Email)
        ErrorText(error)
        Button("Delete my account", Modifier.fillMaxWidth(), Weight.Danger, enabled = if (preview.needsPassword) typed.isNotEmpty() else typed.trim().equals(email, true)) {
            val app = context.app
            launch {
                val done = space.request("POST", "/me/delete", if (preview.needsPassword) jsonOf("password" to typed) else jsonOf("email" to typed.trim())) { error = it }
                if (done != null) app.scope.launch {
                    app.accounts.remove(space)
                    app.accounts.current.value?.tell("The account of $email is deleted")
                }
            }
        }
    }
}

// Data.

@Composable
private fun DataSettings() = FormPage("Import, export and calendar") {
    val ui = ui
    val state = state
    Part("Import", Symbol.Upload, "Bring your tasks along from another app, or from an export of Wobbo. You choose what to add on the website, and find it here right after.") { Button("Import on the website", icon = Symbol.Upload) { ui.web("/settings/data") } }
    if (state.data.server.accountSync) Part("Keep in sync", Symbol.Repeat, "Keep Wobbo and another account the same, both ways or only one. You set it up on the website, and what changes shows up here too.") { Button("Sync on the website", icon = Symbol.Repeat) { ui.web("/settings/data") } }
    Part("Export", Symbol.Download, "Save all projects, tasks and comments you have access to, including completed tasks, as a JSON file.") {
        val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
            if (uri != null) ui.launch {
                // Android made the file already, and an empty one looks like a backup.
                suspend fun discard() = withContext(Dispatchers.IO) { runCatching { DocumentsContract.deleteDocument(ui.context.contentResolver, uri) } }
                try {
                    val text = ui.space.api.send("GET", "/export").body
                    withContext(Dispatchers.IO) { ui.context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(text) } }
                    ui.tell("Export saved")
                } catch (error: ApiError) {
                    discard()
                    ui.space.tell(error.message.ifEmpty { "This isn’t possible while offline" }, error = true)
                } catch (error: java.io.IOException) {
                    discard()
                    ui.space.tell("The file couldn’t be saved", error = true)
                }
            }
        }
        Button("Save export", icon = Symbol.Download) { save.launch("wobbo-${state.today}.json") }
    }
    Part("Calendar", Symbol.Calendar, "Show tasks with a date in your calendar app, by subscribing to a private link. Anyone who has the link can see these tasks.") {
        // Only known right after creating it.
        var link by remember { mutableStateOf("") }
        val has = state.user?.hasCalendar == true
        var busy by remember { mutableStateOf(false) }
        fun create() {
            // A second tap can come before the button knows.
            if (busy) return
            busy = true
            ui.ask("POST", "/me/calendar") { link = ui.space.account.server + it["path"].text.orEmpty() }.invokeOnCompletion { busy = false }
        }
        if (link.isNotEmpty()) {
            LinkRow(link, "Calendar link")
            Small("Copy it now, it won’t be shown again.")
        }
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button(if (has) "Create a new link" else "Create link", busy = busy) { if (has) ui.ask("Create a new calendar link?", "Calendars that use the current one stop updating.", "Create new link") { create() } else create() }
            if (has) Button("Remove link") { ui.ask("Remove the calendar link?", "Calendars that use it stop updating.", "Remove calendar link") { ui.ask("DELETE", "/me/calendar") { link = ""; ui.tell("Calendar link removed") } } }
        }
    }
}

@Composable
private fun Tips() = FormPage("Tips") {
    val ui = ui
    val state = state
    @Composable
    fun Tip(what: String, meaning: String) = Column(Modifier.padding(vertical = 5.dp)) {
        Text(what, style = type.titleSmall)
        Small(meaning)
    }
    Part("With your fingers") {
        Tip("Tap the circle", "Complete a task")
        Tip("Tap its name", "See and change everything about it")
        Tip("Swipe to the right", "Complete it")
        Tip("Swipe to the left", "Pick a date")
        Tip("Hold it", "Select it, and tap others to select several")
        Tip("Hold and drag", "Move it to another place, section or day")
        Tip("Pull down", "Check for changes")
    }
    Part("Without opening the app") {
        Tip("Hold the icon of Wobbo", "Add a task, search or go to today")
        if (Widgets.canPlace(ui.context)) Tip("Widgets", "See your lists on the home screen and check things off. Add them under Settings, General.")
        Tip("Share something to Wobbo", "Add it as a task, such as a page or a message")
    }
    Part("Type these when adding a task", about = "Recognized words light up. Tap one to keep it as plain text.") {
        Tip("tomorrow 17:00, next friday, 5 jan, in 2 weeks", "Date and time")
        Tip("every day, every 2 weeks on mon, every last day", "Repeat")
        Tip("every! 3 days", "Repeat, counting from when you complete it")
        if (state.uses(Feature.Chores)) Tip("every ~2 weeks, about every month", "Repeat roughly, never overdue")
        if (state.uses(Feature.Waiting)) Tip("wait until monday, wait until &task", "Hide it until then")
        Tip("&task", "Mention another task")
        Tip("#project /section", "Where it goes")
        Tip("@label", "Label")
        Tip("+name", "Assign")
        Tip("p1, p2, p3", "Priority")
        Small("Paste a list to add every line as a task.")
    }
    Part("In descriptions and comments") {
        Tip("**bold**, *italic*, ~~gone~~", "Bold, italic and crossed out")
        Tip("- item, 1. item", "A list")
        Tip("- [ ] item", "A box to check off")
        Tip("# title, > quote, `code`", "Titles, quotes and code")
        Tip("[name](https://…)", "A link with a name")
    }
}

private const val SOURCE = "https://github.com/timvisee/wobbo"

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun About() = FormPage("About") {
    val ui = ui
    val server = state.data.server
    Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
        Mascot(Mood.Hello, 104.dp)
        Column {
            Text("Wobbo", style = type.headlineMedium)
            Small("App ${BuildConfig.VERSION_NAME}")
            if (server.version != null) Small("Server ${server.version}")
        }
    }
    Text("A calm todo app for yourself, your household or your team, that runs on a server of your own.${if (server.name != "Wobbo") " This one is called ${server.name}." else ""}")
    for ((path, title, about) in listOf(
        Triple("", "Wobbo on GitHub", "The source code"), Triple("/releases", "What’s new", "What changed in each version"), Triple("/blob/master/docs/features.md", "Everything it can do", "With tips, and what you can type"),
        Triple("/tree/master/docs", "Documentation", "About running a server, backups and the API"), Triple("/issues", "Report a problem", "Or suggest something"),
    )) Column(Modifier.fillMaxWidth().clip(shapes.small).clickable { ui.link(SOURCE + path) }.padding(vertical = 8.dp)) {
        Text(title, style = type.bodyLarge)
        Small(about)
    }
    Part("Meet Wobbo", about = "The face of the app. Sometimes tips over, and always comes back up. You’ll run into each other here and there.") {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for (mood in Mood.entries) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Mascot(mood, 88.dp)
                Small(mood.title)
            }
        }
    }
}
