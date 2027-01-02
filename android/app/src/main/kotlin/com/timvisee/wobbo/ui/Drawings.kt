// The mascot and the scenes, drawn the same as on the website. See `Mascot.svelte`,
// `Landscape.svelte` and `HeaderArt.svelte` in `web/src/ui`.

package com.timvisee.wobbo.ui

import kotlin.coroutines.coroutineContext
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.platform.LocalConfiguration
import com.timvisee.wobbo.core.HEADERS
import com.timvisee.wobbo.core.json
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.animation.core.LinearEasing
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.float
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import androidx.compose.animation.core.*
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.core.view.WindowCompat
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.core.Season
import com.timvisee.wobbo.core.isNewYear
import com.timvisee.wobbo.core.mix
import java.time.LocalDate
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.sin

private val paths = HashMap<String, Path>()
private fun pathOf(text: String): Path = paths.getOrPut(text) { PathParser().parsePathString(text).toPath() }

private fun DrawScope.fill(path: String, color: Color, alpha: Float = 1f) = drawPath(pathOf(path), color, alpha)
private fun DrawScope.line(path: String, color: Color, width: Float, alpha: Float = 1f) =
    drawPath(pathOf(path), color, alpha, Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round))
private fun DrawScope.dot(x: Float, y: Float, radius: Float, color: Color, alpha: Float = 1f) = drawCircle(color, radius, Offset(x, y), alpha)

/** Draw on a grid of its own size, which covers all of it. The rest falls off at the top and sides. */
private fun DrawScope.covering(width: Float, height: Float, anchorX: Float = 0.5f, draw: DrawScope.() -> Unit) = clipRect {
    val scale = max(size.width / width, size.height / height)
    withTransform({
        translate((size.width - width * scale) * anchorX, size.height - height * scale)
        scale(scale, scale, Offset.Zero)
    }, draw)
}

enum class Mood(val title: String) { Hello("Says hello"), Calm("All is well"), Happy("You did it"), Puzzled("Can’t find it"), Sleepy("Offline"), Working("Maintenance") }

@Composable
fun Mascot(mood: Mood, size: Dp = 112.dp, modifier: Modifier = Modifier) {
    // How much of each mood there is, as one turns into the other.
    val shares = remember { Mood.entries.map { Animatable(if (it == mood) 1f else 0f) } }
    // Rocks a bit, like a toy that tips over and comes back up. Everything starts and ends at rest.
    val tilt = remember { Animatable(0f) }
    val wave = remember { Animatable(0f) }
    LaunchedEffect(mood) {
        for (each in Mood.entries) launch { shares[each.ordinal].animateTo(if (each == mood) 1f else 0f, tween(320, easing = LinearEasing)) }
        launch {
            if (mood != Mood.Sleepy) tilt.animateTo(-9f, tween(240, easing = FastOutSlowInEasing))
            tilt.animateTo(0f, spring(dampingRatio = 0.22f, stiffness = 60f))
        }
        launch {
            if (mood == Mood.Hello) repeat(3) {
                wave.animateTo(1f, tween(420, easing = FastOutSlowInEasing))
                wave.animateTo(0f, tween(420, easing = FastOutSlowInEasing))
            } else wave.animateTo(0f, tween(200))
        }
    }
    Canvas(modifier.size(size)) {
        scale(this.size.width / 120, this.size.height / 120, Offset.Zero) {
            drawOval(ink, Offset(33f, 102f), Size(54f, 8f), 0.13f)
            rotate(tilt.value, Offset(60f, 104f)) { body({ shares[it.ordinal].value }, wave.value) }
            for (each in Mood.entries) shares[each.ordinal].value.let { if (it > 0) bits(each, it) }
        }
    }
}

/** The face from the icon, which comes down while pulling, rocks from side to side while refreshing, and jumps when that worked. */
@Composable
fun Wobbling(pulled: () -> Float, refreshing: Boolean, refreshed: Boolean, modifier: Modifier = Modifier) {
    val rock = remember { Animatable(0f) }
    val grin = remember { Animatable(0f) }
    val jump = remember { Animatable(0f) }
    LaunchedEffect(refreshing, refreshed) {
        if (refreshed) {
            launch { rock.animateTo(0f, spring(dampingRatio = 0.35f, stiffness = 300f)) }
            launch { grin.animateTo(1f, tween(160)) }
            if (refreshing) jump.animateTo(1f, tween(700, easing = LinearEasing))
        } else {
            jump.snapTo(0f)
            launch { grin.animateTo(0f, tween(160)) }
            // Without animations these would be over at once.
            if (refreshing && coroutineContext[MotionDurationScale]?.scaleFactor != 0f) while (true) {
                rock.animateTo(11f, tween(325, easing = FastOutSlowInEasing))
                rock.animateTo(-11f, tween(325, easing = FastOutSlowInEasing))
            }
            rock.animateTo(0f, tween(200))
        }
    }
    val said = if (refreshing) Modifier.semantics {
        contentDescription = if (refreshed) "Up to date" else "Refreshing"
        liveRegion = LiveRegionMode.Polite
    } else Modifier
    Canvas(modifier.then(said).size(44.dp).graphicsLayer {
        val far = pulled().coerceIn(0f, 1.4f)
        alpha = (far * 1.6f).coerceAtMost(1f)
        // Up and down again, and once more but lower.
        val height = jump.value.let { if (it < 0.6f) sin(it / 0.6f * PI.toFloat()) else 0.3f * sin((it - 0.6f) / 0.4f * PI.toFloat()) }
        translationY = far * 58.dp.toPx() - size.height - height * 12.dp.toPx()
        // Tips over further with every bit that is pulled, as if it's held.
        rotationZ = if (refreshing || refreshed) rock.value else -11f * sin(far * 2 * PI.toFloat())
        transformOrigin = TransformOrigin(0.5f, 0.92f)
    }) {
        scale(size.width / 48, size.height / 48, Offset.Zero) {
            jump.value.let { if (it > 0 && it < 1) confetti(it) }
            drawRoundRect(apricot, Offset(4f, 4f), Size(40f, 40f), CornerRadius(9.5f))
            dot(17.4f, 20.1f, 2.7f, ink)
            line("M26 20.1l2.7 2.7 5.3-6", ink, 3.1f)
            if (grin.value < 1) line("M15.7 28.7c3.9 5.8 12.7 5.8 16.6 0", ink, 3.1f, 1 - grin.value)
            if (grin.value > 0) fill("M14.5 27.2h19c0 6.6-4 10.6-9.5 10.6s-9.5-4-9.5-10.6Z", ink, grin.value)
        }
    }
}

/** Flies to all sides from behind the face, on a grid of 48. */
private fun DrawScope.confetti(time: Float) {
    val colors = listOf(Color(0xFFFFC94D), Color(0xFF4FB286), Color(0xFF6C8CF5), apricot)
    val far = 20 + 24 * (1 - (1 - time) * (1 - time))
    for (i in 0 until 10) rotate(i * 36f + 18, Offset(24f, 24f)) {
        val out = far * (if (i % 2 == 0) 1f else 0.84f)
        drawLine(colors[i % colors.size], Offset(24f, 24 - out), Offset(24f, 24 - out - 4), 3f, StrokeCap.Round, alpha = ((1 - time) * 2).coerceAtMost(1f))
    }
}

private val ink = Color(0xFF43190F)
private val apricot = Color(0xFFFFA566)
private val shade = Color(0xFFF27650)

/** Where an arm starts, the point that it bends towards, and where it ends. */
private class Arm(vararg val points: Float)
private val left = Arm(27f, 70f, 16f, 74f, 14f, 84f)
private val leftUp = Arm(28f, 60f, 15f, 53f, 13f, 38f)
private fun rightOf(mood: Mood) = when (mood) {
    Mood.Happy -> Arm(92f, 60f, 105f, 53f, 107f, 38f)
    Mood.Hello -> Arm(92f, 64f, 105f, 59f, 108f, 44f)
    Mood.Puzzled -> Arm(92f, 72f, 107f, 74f, 107f, 59f)
    else -> Arm(93f, 70f, 104f, 74f, 106f, 84f)
}
private val rights = Mood.entries.map(::rightOf)

/** An arm between those of all moods, by how much there is of each. */
private fun DrawScope.arm(share: (Mood) -> Float, of: (Mood) -> Arm) {
    fun at(i: Int) = Mood.entries.fold(0f) { sum, mood -> sum + of(mood).points[i] * share(mood) }
    val path = Path().apply {
        moveTo(at(0), at(1))
        quadraticTo(at(2), at(3), at(4), at(5))
    }
    drawPath(path, shade, style = Stroke(8f, cap = StrokeCap.Round))
}

private fun DrawScope.body(share: (Mood) -> Float, wave: Float) {
    arm(share) { if (it == Mood.Happy) leftUp else left }
    rotate(-14 * wave, Offset(92f, 64f)) { arm(share) { rights[it.ordinal] } }
    fill("M60 22C85 22 97 32 98 59C99 89 84 105 60 105C36 105 21 89 22 59C23 32 35 22 60 22Z", apricot)
    fill("M22.3 70C25 93 39 105 60 105S95 93 97.7 70C92 88 78 96 60 96S28 88 22.3 70Z", shade, 0.55f)
    for (x in listOf(35f, 85f)) drawOval(Color(0xFFEE4F5E), Offset(x - 5.5f, 67.2f), Size(11f, 7.6f), 0.26f)
    // What moods have in common stays, instead of fading out and in.
    fun of(vararg moods: Mood) = moods.fold(0f) { sum, mood -> sum + share(mood) }.coerceIn(0f, 1f)
    val asleep = of(Mood.Sleepy)
    val puzzled = of(Mood.Puzzled)
    val happy = of(Mood.Happy)
    val working = of(Mood.Working)
    if (asleep > 0) line("M39 57q6 5 12 0M69 57q6 5 12 0M55 77q5 3 10 0", ink, 5f, asleep)
    if (puzzled > 0) {
        line("M73 43q6-5 12-1", ink, 4.5f, puzzled)
        line("M50 79q5-6 10-1t10-2", ink, 5f, puzzled)
    }
    if (happy > 0) {
        fill("M44 71h32c0 12-7 18-16 18s-16-6-16-18Z", ink, happy)
        line("M44 71h32c0 12-7 18-16 18s-16-6-16-18Z", ink, 4f, happy)
        line("M54 85q6-5 12 0", apricot, 5f, happy)
    }
    of(Mood.Hello, Mood.Calm, Mood.Happy).let { if (it > 0) line("M64 56l5.6 5.6L81 49", ink, 6.2f, it) }
    of(Mood.Hello, Mood.Calm, Mood.Working).let { if (it > 0) line("M43 74c8 12 26 12 34 0", ink, 6.2f, it) }
    if (asleep < 1) dot(46f, 56f, 5.6f, ink, 1 - asleep)
    of(Mood.Puzzled, Mood.Working).let { if (it > 0) dot(76f, 56f, 5.6f, ink, it) }
    if (working > 0) {
        fill("M29 37C31 19 43 12 60 12s29 7 31 25Z", Color(0xFFFFC94D), working)
        line("M23 38h74M60 13v17", Color(0xFFF0A92E), 7f, working)
    }
}

private fun DrawScope.bits(mood: Mood, alpha: Float) {
    val gray = Color(0xFF8E9BB3)
    when (mood) {
        Mood.Happy -> {
            line("M27 17l3 5", Color(0xFFFFC94D), 5f, alpha)
            line("M60 5v5", Color(0xFF4FB286), 5f, alpha)
            line("M93 17l-3 5", Color(0xFF6C8CF5), 5f, alpha)
            dot(8f, 24f, 2.5f, apricot, alpha)
            dot(112f, 24f, 2.5f, apricot, alpha)
        }
        Mood.Sleepy -> {
            line("M95 27h8l-8 9h8", gray, 3.5f, alpha)
            line("M108 10h6l-6 7h6", gray, 3f, alpha)
        }
        Mood.Puzzled -> {
            line("M101 17c0-9 13-9 13 0c0 6-6 5-6 11", gray, 4.5f, alpha)
            dot(108f, 36f, 2.25f, gray, alpha)
        }
        else -> Unit
    }
}

@Composable
fun Icon(symbol: Symbol, color: Color = tones.text, size: Dp = 20.dp, fill: Boolean = false, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        scale(this.size.width / 24, this.size.height / 24, Offset.Zero) {
            if (fill) fill(symbol.line, color) else symbol.tone?.let { fill(it, color, 0.2f) }
            line(symbol.line, color, if (symbol == Symbol.More) 3f else 1.8f)
        }
    }
}

// The scene of a day.

/** The clock and other icons of the phone, on a page that is [dark]. Someone's own colors can be that in the light theme. */
@Composable
fun BarsOn(dark: Boolean) {
    val activity = LocalActivity.current ?: return
    val screen = LocalConfiguration.current
    DisposableEffect(activity, dark, screen) {
        val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        bars.isAppearanceLightStatusBars = !dark
        bars.isAppearanceLightNavigationBars = !dark
        onDispose {}
    }
}

/** The clock and other icons of the phone in the color of [light], while something is drawn behind them. */
@Composable
fun StatusBarOn(light: Light) {
    val activity = LocalActivity.current ?: return
    val dark = tones.dark
    // Turning the phone starts over with its own.
    val screen = LocalConfiguration.current
    DisposableEffect(activity, light, dark, screen) {
        val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        bars.isAppearanceLightStatusBars = light == Light.Day
        onDispose { bars.isAppearanceLightStatusBars = !dark }
    }
}

enum class Light(sky: List<String>, hills: List<String>, sun: String, window: String, wall: String, roof: String, ink: String) {
    Night(listOf("#0d1730", "#22335c", "#43507d"), listOf("#2c3a63", "#1f2c4e", "#141f3a"), "#f3ecd2", "#ffc95c", "#33436f", "#0e172c", "#f2f4fb"),
    Dawn(listOf("#53689f", "#d99a9d", "#fbd3a4"), listOf("#a27f97", "#6c6386", "#3d4566"), "#ffe9b8", "#ffd98a", "#f3dfd3", "#8d4350", "#ffffff"),
    Day(listOf("#5fa8d6", "#a5d3e8", "#e4f1ec"), listOf("#9cc5ae", "#5f9d80", "#2f7059"), "#fff3c0", "#35566b", "#fbf7ec", "#c4573c", "#0f2c3d"),
    Dusk(listOf("#2c2f66", "#a4517c", "#f39a63"), listOf("#7d416f", "#4d3160", "#2a2146"), "#ffd27a", "#ffd06b", "#6d4672", "#1f1838", "#ffffff");

    val sky = sky.map { it.toColor() }
    val hills = hills.map { it.toColor() }
    val sun = sun.toColor()
    val window = window.toColor()
    val wall = wall.toColor()
    val roof = roof.toColor()
    val ink = ink.toColor()

    companion object {
        fun at(hour: Float) = if (hour < 6 || hour >= 21) Night else if (hour < 9) Dawn else if (hour < 17) Day else Dusk
    }
}

/** Other hills for a season, and trees that don't have their color. */
private class Seasonal(vararg hills: String, trees: String? = null) {
    val hills = hills.map { it.toColor() }
    val trees = trees?.toColor() ?: this.hills[2]
}
private val SEASONAL = mapOf(
    (Season.Winter to Light.Night) to Seasonal("#46578a", "#35446f", "#8393bd", trees = "#1a2747"),
    (Season.Winter to Light.Dawn) to Seasonal("#b995a8", "#a395b5", "#dcd3e2", trees = "#4a4f74"),
    (Season.Winter to Light.Day) to Seasonal("#e3eef2", "#c4dae3", "#f7fbfc", trees = "#2f6a5b"),
    (Season.Winter to Light.Dusk) to Seasonal("#a7789a", "#7d6190", "#b9a6c9", trees = "#33285a"),
    (Season.Spring to Light.Day) to Seasonal("#b5d79f", "#7db57a", "#3b7f5a"),
    (Season.Autumn to Light.Day) to Seasonal("#e0bd78", "#c08c4c", "#7d5a35", trees = "#a84f2b"),
)

private val TREES = listOf(Triple(150f, 806f, 1f), Triple(212f, 800f, 0.68f), Triple(668f, 815f, 0.95f), Triple(728f, 818f, 0.64f), Triple(1180f, 806f, 0.8f))
private val SKY_STARS = listOf(
    Triple(140f, 90f, 2f), Triple(300f, 210f, 1.5f), Triple(420f, 70f, 2.5f), Triple(560f, 160f, 1.5f), Triple(690f, 60f, 2f), Triple(830f, 190f, 2f), Triple(960f, 90f, 1.5f), Triple(1090f, 230f, 2.5f),
    Triple(220f, 330f, 1.5f), Triple(1010f, 330f, 1.5f), Triple(620f, 300f, 1.5f), Triple(360f, 420f, 2f), Triple(80f, 470f, 1.5f), Triple(540f, 400f, 2f),
)

/** With [aside], the sun and moon stay in the corner, so that there is room for text in the sky. There are no fireworks behind it either. */
@Composable
fun Landscape(hour: Float, aside: Boolean = false, modifier: Modifier = Modifier) {
    val today = LocalDate.now()
    val season = Season.at(today)
    val light = Light.at(hour)
    Box(modifier) {
        Hills(hour, aside, season, Modifier.matchParentSize())
        Weather(season, !aside && today.isNewYear && (light == Light.Dusk || light == Light.Night), Modifier.matchParentSize())
    }
}

@Composable
private fun Hills(hour: Float, aside: Boolean, season: Season, modifier: Modifier) = Canvas(modifier) {
    val light = Light.at(hour)
    val seasonal = SEASONAL[season to light]
    val hills = seasonal?.hills ?: light.hills
    val snow = season == Season.Winter
    // On white hills, a path of the sky's color can't be seen.
    val path = if (snow && light == Light.Day) Color(0xFF7F9FAE) else light.sky[2]
    val progress = if (light == Light.Night) ((hour + 3) % 24) / 9 else (hour - 6) / 15
    val climb = sin(progress * PI).toFloat()
    val x = if (aside) 1000 + progress * 230 else 330 + progress * 400
    val y = if (aside) 285 - climb * 60 else 570 - climb * 170
    // With little height, as on a phone on its side, the hills go on at the right. That keeps the house in sight.
    val wide = aside && size.width > size.height * 3.2f
    val width = if (wide) 3199f else 1600f
    covering(width, 900f, 0f) {
        fun hill(path: String, color: Color) {
            fill(path, color)
            // Mirrored, so that both halves meet. They overlap a bit, to not leave a line.
            if (wide) withTransform({
                translate(width, 0f)
                scale(-1f, 1f, Offset.Zero)
            }) { fill(path, color) }
        }
        drawRect(Brush.verticalGradient(0f to light.sky[0], 0.45f to light.sky[1], 0.8f to light.sky[2], startY = 0f, endY = 870f), size = Size(width, 870f))
        if (light == Light.Night) for ((sx, sy, r) in SKY_STARS) {
            dot(sx, sy, r, Color.White, 0.8f)
            if (wide) dot(sx + 1600, sy, r, Color.White, 0.8f)
        }
        dot(x, y, 104f, light.sun, 0.14f)
        dot(x, y, 74f, light.sun, 0.18f)
        dot(x, y, 47f, light.sun)
        hill("M0 640C160 590 300 560 470 590s330 70 540 4 390-64 590 6V870H0Z", hills[0])
        translate(430f, 664f) {
            for ((sx, sy, r) in listOf(Triple(36f, -128f, 7f), Triple(45f, -148f, 10f), Triple(60f, -172f, 13f))) dot(sx, sy, r, light.sky[2], 0.5f)
            fill("M28 -112h15v44H28z", light.roof)
            fill("M-50 -60H50V14H-50z", light.wall)
            fill("M-66 -54L0 -108L66 -54z", light.roof)
            if (snow) fill("M-66 -54L0 -108L66 -54L52 -54L34 -62L18 -52L0 -64L-16 -54L-34 -64L-48 -54Z", Color.White, 0.92f)
            fill("M-33 -40h11v11h-11zM-20 -40h11v11h-11zM-33 -27h11v11h-11zM-20 -27h11v11h-11zM12 -40h22V14H12z", light.window)
        }
        hill("M0 738C130 700 280 662 430 662S740 744 960 726s420-86 640-34V870H0Z", hills[1])
        fill("M443 662C470 700 408 728 446 800H500C452 736 508 704 463 663Z", path, 0.3f)
        hill("M0 820C220 770 420 782 640 808S1160 812 1600 758V900H0Z", hills[2])
        for ((tx, ty, scale) in TREES) translate(tx, ty) {
            scale(scale, scale, Offset.Zero) {
                fill("M0 -138L27 -76H15L40 6H-40L-15 -76H-27Z", seasonal?.trees ?: hills[2])
                if (snow) fill("M0 -138L19 -94L9 -100L0 -92L-9 -100L-19 -94Z", Color.White, 0.92f)
            }
        }
    }
}

// The top of a project, in shades of one color and a few that go with it. The
// drawings are made by design/headers, and come from the website.

private class Shades(color: Color, dark: Boolean) {
    private val hex = color.toHex()
    private val night = "#12161a"
    val sky = mix(if (dark) night else "#ffffff", hex, if (dark) 0.22 else 0.18).toColor()
    val low = mix(if (dark) night else "#ffffff", hex, if (dark) 0.14 else 0.11).toColor()
    private val all = mapOf(
        "near" to mix(if (dark) night else "#1d2b29", hex, if (dark) 0.8 else 0.82).toColor(), "mid" to mix(if (dark) night else "#ffffff", hex, if (dark) 0.57 else 0.68).toColor(),
        "far" to mix(if (dark) night else "#ffffff", hex, 0.38).toColor(), "sky" to sky, "paper" to if (dark) mix("#cfd0cb", hex, 0.22).toColor() else Color(0xFFFFFDF8),
        "glow" to if (dark) Color(0xFFE8CF8B) else Color(0xFFFFE09A), "pop" to if (dark) Color(0xFFCF7459) else Color(0xFFF08A6C),
    )
    operator fun get(name: String) = all[name] ?: sky
}

private class Shape(val shade: String, val path: Path, val opacity: Float, /** Of the line, if it is one. */ val width: Float?)

/** Those that were shown, as reading them takes a moment. */
private val drawings = java.util.concurrent.ConcurrentHashMap<String, List<Shape>>()

private fun readDrawing(context: android.content.Context, name: String): List<Shape> = drawings.getOrPut(name) {
    runCatching {
        json.parseToJsonElement(context.assets.open("$name.json").use { it.readBytes() }.decodeToString()).jsonArray.map { each ->
            val parts = each.jsonArray.map { it.jsonPrimitive }
            Shape(parts[0].content, PathParser().parsePathString(parts[1].content).toPath(), parts.getOrNull(2)?.float ?: 1f, parts.getOrNull(3)?.float)
        }
    }.getOrDefault(emptyList())
}

@Composable
fun HeaderArt(name: String, color: Color, dark: Boolean = tones.dark, modifier: Modifier = Modifier) {
    val shades = remember(color, dark) { Shades(color, dark) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val shapes by produceState(drawings[name].orEmpty(), name) { value = withContext(Dispatchers.IO) { if (name in HEADERS) readDrawing(context, name) else emptyList() } }
    Canvas(modifier) {
        drawRect(Brush.verticalGradient(listOf(shades.sky, shades.low)))
        covering(1600f, 200f) {
            for (shape in shapes) drawPath(shape.path, shades[shape.shade], shape.opacity, if (shape.width == null) Fill else Stroke(shape.width, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}
