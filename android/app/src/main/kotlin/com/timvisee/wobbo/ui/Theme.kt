package com.timvisee.wobbo.ui

import android.content.Context
import android.os.Build
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.timvisee.wobbo.R
import com.timvisee.wobbo.core.Appearance
import com.timvisee.wobbo.core.CORNERS
import com.timvisee.wobbo.core.Palette
import com.timvisee.wobbo.core.Palettes
import com.timvisee.wobbo.core.SIZES
import com.timvisee.wobbo.core.colorOf
import com.timvisee.wobbo.core.onAccent
import com.timvisee.wobbo.core.palettes

/** The colors of a surface and what is on it. */
@Immutable
class Tones(val palette: Palette) {
    val dark = palette.dark
    val background = palette.background.toColor()
    val side = palette.side.toColor()
    val raised = palette.raised.toColor()
    val hover = palette.hover.toColor()
    val row = palette.row.toColor()
    val column = palette.column.toColor()
    val text = palette.text.toColor()
    val muted = palette.muted.toColor()
    val line = palette.line.toColor()
    val lineSoft = palette.lineSoft.toColor()
    val accent = palette.accent.toColor()
    val accentSoft = palette.accentSoft.toColor()
    val fill = palette.fill.toColor()
    val onAccent = palette.onAccent.toColor()
    val today = palette.today.toColor()
    val danger = palette.danger.toColor()
    val soon = palette.soon.toColor()
    val overdue = palette.overdue.toColor()
    val tomorrow = palette.tomorrow.toColor()
    private val priorities = listOf(palette.p1, palette.p2, palette.p3, palette.p4).map { it.toColor() }
    fun priority(level: Int) = priorities[(level - 1).coerceIn(0, 3)]
}

fun String.toColor() = Color(0xFF000000 or substring(1).toLong(16))
fun Color.toHex() = "#%06x".format(toArgb() and 0xFFFFFF)
fun colorNamed(name: String?) = Color(colorOf(name ?: "gray"))

/** What someone chose about how everything looks. */
@Immutable
class Style(val tasks: Tones?, val side: Tones, val round: Float, val rowPadding: Int, val taskStyle: String?)

val LocalTones = compositionLocalOf<Tones> { error("There is no theme") }
val LocalStyle = staticCompositionLocalOf<Style> { error("There is no theme") }
val tones: Tones @Composable get() = LocalTones.current

@OptIn(ExperimentalTextApi::class)
private fun family(resource: Int, lowest: Int = 400) = FontFamily(
    listOf(400, 500, 600, 700).map { weight -> Font(resource, FontWeight(weight), variationSettings = FontVariation.Settings(FontVariation.weight(maxOf(weight, lowest)))) },
)
private val families = mapOf(
    "inter" to R.font.inter, "rounded" to R.font.nunito, "serif" to R.font.merriweather, "literata" to R.font.literata, "legible" to R.font.atkinson, "mono" to R.font.jetbrains_mono,
)
private val loaded = HashMap<String, FontFamily>()
fun fontNamed(name: String?): FontFamily = families[name]?.let { loaded.getOrPut(name!!) { family(it) } } ?: FontFamily.Default

@Composable
fun isDark(theme: String): Boolean = if (theme == "system") isSystemInDarkTheme() else theme == "dark"

/** What to take from the colors that Android makes of the wallpaper. */
enum class FromDevice { Nothing, Accent, Everything }
@get:ChecksSdkIntAtLeast(api = 31)
val hasDeviceColors = Build.VERSION.SDK_INT >= 31

@RequiresApi(31)
@Composable
fun deviceAccent(dark: Boolean): Color {
    val context = LocalContext.current
    // The activity isn't made again when only these colors change.
    val configuration = LocalConfiguration.current
    return remember(dark, configuration) { if (dark) dynamicDarkColorScheme(context).primary else dynamicLightColorScheme(context).primary }
}

@Composable
fun paletteFor(look: Appearance, dark: Boolean, accent: String, device: FromDevice): Palettes {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    return remember(look, dark, accent, device, configuration) { palettesFor(context, look, dark, accent, device) }
}

fun palettesFor(context: Context, look: Appearance, dark: Boolean, accent: String, device: FromDevice): Palettes {
    if (device == FromDevice.Nothing || !hasDeviceColors) return palettes(look, dark, accent)
    val scheme = if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    val own = mapOf("accent" to scheme.primary.toHex())
    val both = when {
        device == FromDevice.Everything -> (own + ("background" to scheme.surface.toHex())).let { if (dark) look.copy(light = emptyMap(), dark = it) else look.copy(light = it, dark = emptyMap()) }
        // The other colors are still those of the look.
        dark -> look.copy(dark = look.dark + own)
        else -> look.copy(light = look.light + own)
    }
    return palettes(both, dark, accent)
}

@Composable
fun WobboTheme(look: Appearance = Appearance(), dark: Boolean = isSystemInDarkTheme(), accent: String = "green", device: FromDevice = FromDevice.Nothing, content: @Composable () -> Unit) {
    val palettes = paletteFor(look, dark, accent, device)
    val page = remember(palettes) { Tones(palettes.page) }
    val round = CORNERS[look.corners] ?: 1f
    val style = remember(palettes, look) {
        Style(palettes.tasks?.let(::Tones), Tones(palettes.side), round, if (look.density == "compact") 7 else if (look.density == "roomy") 15 else 11, look.style)
    }
    val density = LocalDensity.current
    val scale = SIZES[look.size] ?: 1f
    val font = fontNamed(look.font)
    CompositionLocalProvider(
        LocalTones provides page, LocalStyle provides style,
        LocalDensity provides if (scale == 1f) density else Density(density.density, density.fontScale * scale),
    ) {
        MaterialTheme(schemeOf(page), shapesOf(round), remember(font) { typographyOf(font) }) {
            CompositionLocalProvider(LocalContentColor provides page.text, LocalTextStyle provides MaterialTheme.typography.bodyMedium, content = content)
        }
    }
}

/** Another background for a part of the screen, such as a project with a color. */
@Composable
fun Surface(tones: Tones, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalTones provides tones, LocalContentColor provides tones.text) { MaterialTheme(schemeOf(tones), MaterialTheme.shapes, MaterialTheme.typography, content) }
}

@Composable
private fun schemeOf(tones: Tones) = remember(tones) {
    val base = if (tones.dark) darkColorScheme() else lightColorScheme()
    // What Material itself draws is filled with the shade for text.
    val onText = onAccent(tones.palette.accent).toColor()
    with(tones) {
        base.copy(
            primary = accent, onPrimary = onText, primaryContainer = accentSoft, onPrimaryContainer = text, secondary = accent, onSecondary = onText,
            secondaryContainer = accentSoft, onSecondaryContainer = text, tertiary = accent, onTertiary = onText, background = background, onBackground = text,
            surface = background, onSurface = text, surfaceVariant = hover, onSurfaceVariant = muted, surfaceTint = background, error = danger, onError = background,
            outline = line, outlineVariant = lineSoft, surfaceBright = raised, surfaceDim = side, surfaceContainerLowest = background, surfaceContainerLow = raised,
            surfaceContainer = raised, surfaceContainerHigh = raised, surfaceContainerHighest = hover,
        )
    }
}

@Composable
private fun shapesOf(round: Float) = remember(round) {
    Shapes(
        RoundedCornerShape((6 * round).dp), RoundedCornerShape((8 * round).dp), RoundedCornerShape((12 * round).dp), RoundedCornerShape((16 * round).dp), RoundedCornerShape((24 * round).dp),
    )
}

private fun typographyOf(font: FontFamily): Typography {
    fun style(size: Int, height: Int, weight: Int = 400, spacing: Double = 0.0) = TextStyle(fontFamily = font, fontSize = size.sp, lineHeight = height.sp, fontWeight = FontWeight(weight), letterSpacing = spacing.sp)
    return Typography(
        displaySmall = style(32, 38, 700, -0.4), headlineLarge = style(28, 34, 700, -0.3), headlineMedium = style(25, 31, 700, -0.2), headlineSmall = style(21, 27, 700, -0.1),
        titleLarge = style(19, 25, 650), titleMedium = style(16, 22, 650), titleSmall = style(14, 19, 650),
        bodyLarge = style(16, 23), bodyMedium = style(15, 21), bodySmall = style(13, 18),
        labelLarge = style(15, 20, 600), labelMedium = style(13, 17, 500), labelSmall = style(11, 15, 500),
    )
}
