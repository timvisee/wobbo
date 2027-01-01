// What falls from the sky in a season, and fireworks. See `web/src/ui/Weather.svelte`.

package com.timvisee.wobbo.ui

import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import com.timvisee.wobbo.core.Season
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random

private class Kind(val count: Int, val sizes: ClosedFloatingPointRange<Float>, val speeds: ClosedFloatingPointRange<Float>, val sway: Float, val leaf: Boolean, val colors: List<Color>)
private val KINDS = mapOf(
    Season.Winter to Kind(90, 1.4f..4f, 28f..75f, 16f, false, listOf(Color.White)),
    Season.Spring to Kind(26, 3.5f..6f, 22f..48f, 40f, true, listOf(Color(0xFFFFD3DE), Color(0xFFFFF0F4), Color(0xFFFFB9CC))),
    Season.Autumn to Kind(22, 5f..9f, 35f..70f, 46f, true, listOf(Color(0xFFD9652B), Color(0xFFE8A03A), Color(0xFFB8432F), Color(0xFFC98A3C))),
)
private val SPARKS = listOf(Color(0xFFFFC94D), Color(0xFFFF7E67), Color(0xFF8FD8B8), Color(0xFF9DB4FF), Color(0xFFE3B3FF), Color.White)

private fun ClosedFloatingPointRange<Float>.any() = start + Random.nextFloat() * (endInclusive - start)

private class Bit(var x: Float, var y: Float, val size: Float, val speed: Float, var at: Float, val color: Color)
private class Spark(var x: Float, var y: Float, var side: Float, var down: Float)
private class Rocket(val x: Float, var y: Float, val top: Float, val color: Color, var age: Float = 0f, var sparks: List<Spark>? = null)

/** Everything in the air, in dp. */
private class Sky(private val kind: Kind?, private val fireworks: Boolean) {
    private var bits = emptyList<Bit>()
    private val rockets = mutableListOf<Rocket>()
    private var next = 0.3f
    private var width = 0f
    private var height = 0f

    fun move(step: Float) {
        if (width == 0f) return
        if (kind != null) for (bit in bits) {
            bit.at += step
            bit.y += bit.speed * step
            if (bit.y > height + 10) {
                bit.y = -10f
                bit.x = Random.nextFloat() * width
            }
        }
        if (!fireworks) return
        next -= step
        if (next <= 0) {
            next = (0.5f..1.4f).any()
            rockets += Rocket((0.05f..0.95f).any() * width, height * 0.7f, (0.15f..0.4f).any() * height, SPARKS.random())
        }
        for (rocket in rockets) {
            rocket.age += step
            val sparks = rocket.sparks
            if (sparks == null) {
                rocket.y -= (rocket.y - rocket.top + 60) * 2.4f * step
                if (rocket.y <= rocket.top) {
                    val speed = (110f..190f).any()
                    rocket.age = 0f
                    rocket.sparks = List(36) {
                        val angle = it / 36f * 2 * PI.toFloat()
                        val fast = if (it % 2 == 1) speed else speed * 0.55f
                        Spark(rocket.x, rocket.y, cos(angle) * fast, sin(angle) * fast)
                    }
                }
            } else {
                val drag = exp(-1.7f * step)
                for (spark in sparks) {
                    spark.side *= drag
                    spark.down = spark.down * drag + 55 * step
                    spark.x += spark.side * step
                    spark.y += spark.down * step
                }
            }
        }
        rockets.removeAll { it.sparks != null && it.age > BURST }
    }

    fun DrawScope.draw() {
        val dp = density
        if (width != size.width / dp || height != size.height / dp) {
            width = size.width / dp
            height = size.height / dp
            if (kind != null) bits = List((kind.count * sqrt(width * height / 960_000).coerceIn(0.25f, 1.4f)).toInt()) {
                Bit(Random.nextFloat() * width, Random.nextFloat() * height, kind.sizes.any(), kind.speeds.any(), (0f..7f).any(), kind.colors.random())
            }
        }
        if (kind != null) for (bit in bits) {
            val center = Offset((bit.x + sin(bit.at * 1.1f) * kind.sway) * dp, bit.y * dp)
            if (!kind.leaf) drawCircle(bit.color, bit.size * dp, center, 0.85f)
            else rotate(sin(bit.at) * 86, center) {
                val half = Size(bit.size * dp, bit.size * dp * (0.25f + 0.3f * abs(sin(bit.at * 1.7f))))
                drawOval(bit.color, center - Offset(half.width, half.height), half * 2f, 0.95f)
            }
        }
        for (rocket in rockets) {
            val sparks = rocket.sparks
            if (sparks == null) {
                drawLine(rocket.color, Offset(rocket.x, rocket.y) * dp, Offset(rocket.x, rocket.y + 12) * dp, 2.5f * dp, StrokeCap.Round, alpha = 0.9f)
                continue
            }
            val left = 1 - rocket.age / BURST
            for (spark in sparks) drawLine(
                rocket.color, Offset(spark.x - spark.side * 0.1f, spark.y - spark.down * 0.1f) * dp, Offset(spark.x, spark.y) * dp,
                (1.5f + 2 * left) * dp, StrokeCap.Round, alpha = (left * 1.8f).coerceIn(0f, 1f),
            )
        }
    }

    private companion object {
        const val BURST = 1.7f
    }
}

@Composable
fun Weather(season: Season, fireworks: Boolean, modifier: Modifier = Modifier) {
    val kind = KINDS[season]
    if (kind == null && !fireworks) return
    val sky = remember(season, fireworks) { Sky(kind, fireworks) }
    var frame by remember { mutableLongStateOf(0L) }
    LaunchedEffect(sky) {
        // Animations are turned off on this device.
        if (coroutineContext[MotionDurationScale]?.scaleFactor == 0f) return@LaunchedEffect
        while (true) withInfiniteAnimationFrameMillis { time ->
            // Half of the frames look the same, for half of the work.
            if (time - frame < 28) return@withInfiniteAnimationFrameMillis
            if (frame != 0L) sky.move((time - frame).coerceAtMost(40) / 1000f)
            frame = time
        }
    }
    // A layer of its own, so that the hills aren't drawn again for every flake.
    Canvas(modifier.graphicsLayer { clip = true }) {
        // Only to draw again with every frame. The first is there along with the hills.
        frame
        with(sky) { draw() }
    }
}
