// How the app and projects can look. See `appearance.ts` and `looks.ts` in `web/src/lib`.

package com.timvisee.wobbo.core

import kotlinx.serialization.Serializable
import kotlin.math.max
import kotlin.math.min

// Projects.

/** Everyone in the project sees the same. */
@Serializable
data class Look(
    val tint: String? = null,
    /** One of [HEADERS], or `image` for a picture. */
    val header: String? = null,
    val image: String? = null,
    /** Which part of the picture to show, from 0 for the top to 100. */
    val position: Int? = null,
    /** Shown instead of the dot. */
    val emoji: String? = null,
) {
    val isPlain get() = tint == null && header == null && emoji == null

    /** Without the picture, which stays with its project. */
    fun withoutImage(): Look? = copy(header = header.takeIf { it != "image" }, image = null, position = null).takeIf { !it.isPlain }
}

/** To choose from right away. */
val SOME_HEADERS = listOf("hills", "waves", "garden", "kitchen", "work", "confetti", "ribbons")
val EMOJI = listOf("🏡", "🍳", "🌱", "🛒", "✈️", "🎉", "🎁", "📚", "💼", "💻", "🎨", "🎵", "⚽", "🚲", "🐾", "❤️")

/** Hue and strength for each color. The lightness is always the same, so that text stays readable. */
private val TINTS = mapOf(
    "gray" to (258 to 0.35), "red" to (23 to 1.0), "orange" to (53 to 1.0), "yellow" to (88 to 1.1), "green" to (143 to 1.0),
    "teal" to (184 to 1.0), "blue" to (255 to 1.0), "purple" to (298 to 1.0), "pink" to (348 to 1.0), "brown" to (66 to 0.7),
)

// The app.

/** What someone chose for their own look. Only that is stored. */
@Serializable
data class Appearance(
    val light: Map<String, String> = emptyMap(),
    val dark: Map<String, String> = emptyMap(),
    /** Of priorities and dates, see [SIGNAL_NAMES]. The same in light and dark. */
    val signals: Map<String, String> = emptyMap(),
    val font: String? = null,
    val size: String? = null,
    val corners: String? = null,
    val density: String? = null,
    /** How tasks in a list are set apart, with lines by default. */
    val style: String? = null,
)

val COLOR_NAMES = linkedMapOf("background" to "Background", "sidebar" to "Sidebar", "tasks" to "Tasks", "text" to "Text", "accent" to "Accent")
val SIGNAL_NAMES = linkedMapOf("p1" to "Urgent", "p2" to "High", "p3" to "Medium", "overdue" to "Overdue", "today" to "Today", "tomorrow" to "Tomorrow")
val SIGNAL_SETS = linkedMapOf(
    "Calm" to mapOf("p1" to "#b0605c", "p2" to "#a98350", "p3" to "#64849f", "overdue" to "#b0605c", "today" to "#4f7f6c", "tomorrow" to "#74797f"),
    "Bright" to mapOf("p1" to "#e3002b", "p2" to "#ff7a00", "p3" to "#0a7cff", "overdue" to "#e3002b", "today" to "#00934a", "tomorrow" to "#8a3ffc"),
    "Easy to tell apart" to mapOf("p1" to "#d55e00", "p2" to "#e69f00", "p3" to "#0072b2", "overdue" to "#d55e00", "today" to "#0072b2", "tomorrow" to "#a8568a"),
)
val FONTS = linkedMapOf(
    "system" to "Standard", "inter" to "Inter", "rounded" to "Nunito", "serif" to "Merriweather", "literata" to "Literata", "legible" to "Atkinson", "mono" to "JetBrains Mono",
)
val SIZES = linkedMapOf("small" to 0.92f, "normal" to 1f, "large" to 1.1f, "larger" to 1.22f, "largest" to 1.35f)
val CORNERS = linkedMapOf("square" to 0f, "normal" to 1f, "round" to 1.8f)

val PRESETS = linkedMapOf(
    "Paper" to Appearance(
        mapOf("background" to "#fbf8f1", "sidebar" to "#f1ebdf", "text" to "#33302a", "accent" to "#8a4b2a"),
        mapOf("background" to "#24211c", "sidebar" to "#1d1a16", "text" to "#ebe5d9", "accent" to "#e0a884"), font = "serif",
    ),
    "Sepia" to Appearance(
        mapOf("background" to "#f3e7cf", "sidebar" to "#e8d8b8", "tasks" to "#faf1de", "text" to "#4a3621", "accent" to "#8b4a12"),
        mapOf("background" to "#2b2116", "sidebar" to "#231a10", "tasks" to "#382b1d", "text" to "#ecdcc0", "accent" to "#e3aa67"), style = "cards",
    ),
    "Midnight" to Appearance(
        mapOf("background" to "#f3f6fd", "sidebar" to "#16203a", "text" to "#1b2440", "accent" to "#3a55c4"),
        mapOf("background" to "#0c1222", "sidebar" to "#080c18", "tasks" to "#141c33", "text" to "#dbe3f7", "accent" to "#93aaff"),
    ),
    "Bubblegum" to Appearance(
        mapOf("background" to "#fff3f8", "sidebar" to "#ffe2ee", "tasks" to "#ffffff", "text" to "#47203a", "accent" to "#c02a78"),
        mapOf("background" to "#2a1524", "sidebar" to "#21101c", "tasks" to "#3a1f32", "text" to "#f8dfec", "accent" to "#ff96c5"), font = "rounded", corners = "round", style = "cards",
    ),
    "High contrast" to Appearance(
        mapOf("background" to "#ffffff", "sidebar" to "#ffffff", "text" to "#000000", "accent" to "#0b2fb0"),
        mapOf("background" to "#000000", "sidebar" to "#000000", "text" to "#ffffff", "accent" to "#ffe04a"), font = "legible",
    ),
)

/** Something for light mode that fits a color chosen for dark mode, or the other way around. */
private fun translate(key: String, color: String, dark: Boolean): String {
    val (l, c, h) = toLch(color)
    if (key == "accent") return fromLch(if (dark) max(l, 0.76) else min(l, 0.5), c, h)
    if (key == "text") return if ((l > 0.6) == dark) color else fromLch(if (dark) 0.93 else 0.27, min(c, 0.05), h)
    if ((l < 0.6) == dark) return color
    // Tasks stand out by being lighter than what is around them.
    return if (dark) fromLch(if (key == "tasks") 0.31 else min(0.3, 0.19 + (1 - l) * 0.4), min(c, 0.045), h)
    else fromLch(max(0.9, 0.985 - l * 0.12), min(c, 0.035), h)
}

/** What applies in this mode. Follows the other mode for what isn't chosen. */
fun colorsFor(look: Appearance, dark: Boolean): Map<String, String> {
    val own = if (dark) look.dark else look.light
    val other = if (dark) look.light else look.dark
    return COLOR_NAMES.keys.mapNotNull { key ->
        (own[key]?.takeIf(::isHex) ?: other[key]?.takeIf(::isHex)?.let { translate(key, it, dark) })?.let { key to it.lowercase() }
    }.toMap()
}

/** The [fill] is for buttons in the light, if what can be read as text looks different. */
private class Accent(val hue: Double, val tint: Double, val light: String, val dark: String, val fill: String? = null)

private val ACCENT_COLORS = mapOf(
    "green" to Accent(140.0, 1.0, "#4c6b35", "#93c08f"), "apricot" to Accent(62.0, 1.0, "#784b2e", "#ffb27d", "#ffa566"),
    "blue" to Accent(254.0, 1.0, "#2766b8", "#7fb2f0"), "violet" to Accent(298.0, 1.0, "#6d4bb5", "#b39bea"),
    "rose" to Accent(357.0, 1.0, "#b03468", "#ef93b7"), "amber" to Accent(78.0, 1.0, "#8f5a00", "#e0b04f"), "slate" to Accent(250.0, 0.6, "#4a5866", "#aebccb"),
)
/** As it is on buttons. */
fun accentColor(name: String, dark: Boolean) = (ACCENT_COLORS[name] ?: ACCENT_COLORS.getValue("green")).let { if (dark) it.dark else it.fill ?: it.light }

/** All colors for whatever is on a background, as `#rrggbb`. */
data class Palette(
    val dark: Boolean, val background: String, val side: String, val raised: String, val hover: String, val row: String, val column: String,
    val text: String, val muted: String, val line: String, val lineSoft: String,
    val accent: String, val accentSoft: String, val onAccent: String, val today: String,
    val danger: String, val soon: String, val p1: String, val p2: String, val p3: String, val p4: String,
    val overdue: String = danger, val tomorrow: String = soon,
    /** Of buttons and such, with [onAccent] on it. The same as the accent, unless that can only be read as text in another shade. */
    val fill: String = accent,
) {
    /** With the colors that someone chose, in a shade that can be read here. */
    fun with(signals: Map<String, String>): Palette {
        fun of(key: String, usual: String) = signals[key]?.takeIf(::isHex)?.let { readable(it, background, if (key.startsWith("p")) 3.0 else 4.5) } ?: usual
        return copy(p1 = of("p1", p1), p2 = of("p2", p2), p3 = of("p3", p3), overdue = of("overdue", overdue), today = of("today", today), tomorrow = of("tomorrow", tomorrow))
    }
}

fun onAccent(accent: String) = if (isDark(accent)) "#ffffff" else fromLch(0.2, 0.03, toLch(accent).h)

/** The usual colors, which lean towards the accent. The same as in `app.css`. */
private fun standard(dark: Boolean, hue: Double, tint: Double, accent: String): Palette {
    fun shade(light: Pair<Double, Double>, night: Pair<Double, Double>) = (if (dark) night else light).let { (l, c) -> fromLch(l, c * tint, hue) }
    val background = if (dark) fromLch(0.235, 0.0094 * tint, hue) else "#ffffff"
    return Palette(
        dark, background,
        side = shade(0.970 to 0.0062, 0.213 to 0.0096),
        raised = if (dark) fromLch(0.280, 0.0110 * tint, hue) else "#ffffff",
        hover = shade(0.949 to 0.0100, 0.318 to 0.0153),
        row = shade(0.976 to 0.0062, 0.263 to 0.0112),
        column = shade(0.970 to 0.0062, 0.259 to 0.0112),
        text = shade(0.256 to 0.0180, 0.930 to 0.0090),
        muted = shade(0.500 to 0.0236, 0.708 to 0.0221),
        line = shade(0.916 to 0.0114, 0.348 to 0.0178),
        lineSoft = shade(0.949 to 0.0075, 0.306 to 0.0155),
        accent = accent, accentSoft = mix(background, accent, if (dark) 0.17 else 0.13), onAccent = onAccent(accent), today = accent,
        danger = if (dark) "#f08482" else "#ad2c30", soon = if (dark) "#dfb45c" else "#8a5a00",
        p1 = if (dark) "#f07b79" else "#cf3e40", p2 = if (dark) "#f0a05c" else "#d2701f", p3 = if (dark) "#7bb0ee" else "#3176c9",
        p4 = shade(0.635 to 0.0209, 0.619 to 0.0228),
    )
}

/** All colors for a background that someone chose. */
private fun surface(background: String, text: String?, accent: String): Palette {
    val dark = isDark(background)
    val (l, c, h) = toLch(background)
    val ink = text ?: readable(fromLch(if (dark) 0.93 else 0.256, min(c, 0.02), h), background, 4.5)
    fun toward(part: Double) = mix(background, ink, part)
    // On black, small steps can't be seen.
    val lift = if (dark) max(0.0, 0.2 - l) * 0.7 else 0.0
    val raised = fromLch(min(1.0, l + if (dark) 0.045 + lift else 0.03), c, h)
    val side = if (dark) fromLch(max(0.0, l - 0.022), c, h) else toward(0.035)
    val hover = toward(lift + if (dark) 0.12 else 0.08)
    // Someone who chose black on white wants clear lines too.
    val strong = contrast(ink, background) > 20
    val least = if (strong) 7.0 else 4.5
    var part = if (dark) 0.68 else 0.62
    while (part < 1 && listOf(background, side, raised, hover).minOf { contrast(toward(part), it) } < least) part += 0.04
    val muted = toward(min(1.0, part))
    // Has text in both of these on it.
    var soft = 0.17 + lift
    while (soft > 0.08 && mix(background, accent, soft).let { min(contrast(accent, it), contrast(muted, it)) } < 4.5) soft -= 0.01
    fun signal(light: String, night: String, least: Double) = readable(if (dark) night else light, background, least)
    return Palette(
        dark, background, side, raised, hover, row = toward(lift + if (dark) 0.04 else 0.03), column = toward(lift + 0.038),
        text = ink, muted = muted, line = toward(if (strong) 0.4 else lift + if (dark) 0.16 else 0.115), lineSoft = toward(if (strong) 0.28 else lift + if (dark) 0.1 else 0.07),
        accent = accent, accentSoft = mix(background, accent, soft), onAccent = onAccent(accent), today = readable(accent, background, 4.5),
        danger = signal("#ad2c30", "#f08482", 4.5), soon = signal("#8a5a00", "#dfb45c", 4.5),
        p1 = signal("#cf3e40", "#f07b79", 3.0), p2 = signal("#d2701f", "#f0a05c", 3.0), p3 = signal("#3176c9", "#7bb0ee", 3.0), p4 = toward(0.48),
    )
}

/** For the page, the menu and tasks. The last two only differ when their background was chosen. */
data class Palettes(val page: Palette, val side: Palette, val tasks: Palette?)

fun palettes(look: Appearance, dark: Boolean, accentName: String): Palettes {
    val colors = colorsFor(look, dark)
    val named = ACCENT_COLORS[accentName] ?: ACCENT_COLORS.getValue("green")
    val background = colors["background"] ?: if (dark) fromLch(0.235, 0.0094 * named.tint, named.hue) else "#ffffff"
    val text = colors["text"]?.let { readable(it, background, 3.0) }
    fun accentOn(surface: String, least: Double) = readable(colors["accent"] ?: if (isDark(surface)) named.dark else named.light, surface, least)
    val accent = accentOn(background, if ("accent" in colors) 1.6 else 3.0)
    val page = if ("background" in colors || "text" in colors) surface(background, text, accent)
    else if ("accent" in colors) toLch(accent).let { standard(dark, it.h, min(1.0, it.c / 0.06), accent) }
    else standard(dark, named.hue, named.tint, accent)
    // Text that can't be read here is only for the rest of the page.
    fun part(key: String) = colors[key]?.let { color -> surface(color, text?.takeIf { contrast(it, color) >= 4.5 }, accentOn(color, 5.3)) }
    fun Palette.filled(): Palette {
        val fill = named.fill?.takeIf { "accent" !in colors && !isDark(background) }?.let { readable(it, background, 1.6) } ?: return this
        return copy(fill = fill, onAccent = onAccent(fill))
    }
    return Palettes(page.with(look.signals).filled(), (part("sidebar") ?: page.copy(background = page.side)).with(look.signals).filled(), part("tasks")?.with(look.signals)?.filled())
}

/** What is in a project that has a tint of its own. Text keeps the contrast that it has elsewhere. */
fun Palette.tinted(tint: String?): Palette {
    val (hue, strength) = TINTS[tint ?: return this] ?: return this
    fun shade(light: Pair<Double, Double>, night: Pair<Double, Double>) = (if (dark) night else light).let { (l, c) -> fromLch(l, c * strength, hue.toDouble()) }
    val background = shade(0.974 to 0.016, 0.238 to 0.024)
    return copy(
        background = background, raised = if (dark) shade(1.0 to 0.0, 0.282 to 0.028) else "#ffffff",
        hover = shade(0.926 to 0.030, 0.325 to 0.034), row = shade(0.955 to 0.022, 0.268 to 0.028), column = shade(0.948 to 0.024, 0.263 to 0.028),
        line = shade(0.886 to 0.026, 0.365 to 0.032), lineSoft = shade(0.920 to 0.022, 0.318 to 0.028), muted = shade(0.480 to 0.032, 0.725 to 0.026),
        accentSoft = mix(background, accent, if (dark) 0.17 else 0.13),
    )
}

/** Only what someone changed in [mine] since [before], in how it looks [now], as others can change it meanwhile. */
fun mergeLook(before: Look?, mine: Look?, now: Look?): Look? {
    val (old, new, current) = listOf(before, mine, now).map { it ?: Look() }
    val sameHeader = Triple(new.header, new.image, new.position ?: 0) == Triple(old.header, old.image, old.position ?: 0)
    return (if (sameHeader) current else new).copy(
        tint = if (new.tint == old.tint) current.tint else new.tint,
        emoji = if (new.emoji == old.emoji) current.emoji else new.emoji,
    ).takeIf { !it.isPlain }
}
