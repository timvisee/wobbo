// Just enough color math to derive colors that go together and can be read, see
// `web/src/lib/color.ts`. Based on OKLCH, in which equal steps look equal.

package com.timvisee.wobbo.core

import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cbrt
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/** Lightness, chroma and hue. */
data class Lch(val l: Double, val c: Double, val h: Double)

private val HEX = Regex("^#[0-9a-fA-F]{6}$")
fun isHex(text: String?) = text != null && HEX.matches(text)

private fun linear(hex: String) = DoubleArray(3) {
    val value = hex.substring(1 + it * 2, 3 + it * 2).toInt(16) / 255.0
    if (value <= 0.04045) value / 12.92 else ((value + 0.055) / 1.055).pow(2.4)
}

private fun toLab(hex: String): DoubleArray {
    val (r, g, b) = linear(hex)
    val l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    val m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    val s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return doubleArrayOf(
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    )
}

private fun labToLinear(lightness: Double, a: Double, b: Double): DoubleArray {
    val l = (lightness + 0.3963377774 * a + 0.2158037573 * b).pow(3)
    val m = (lightness - 0.1055613458 * a - 0.0638541728 * b).pow(3)
    val s = (lightness - 0.0894841775 * a - 1.291485548 * b).pow(3)
    return doubleArrayOf(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    )
}

private fun toHex(rgb: DoubleArray) = rgb.joinToString("", "#") {
    val part = it.coerceIn(0.0, 1.0)
    val encoded = if (part <= 0.0031308) part * 12.92 else 1.055 * part.pow(1 / 2.4) - 0.055
    (encoded * 255).roundToInt().toString(16).padStart(2, '0')
}

fun toLch(hex: String): Lch {
    val (l, a, b) = toLab(hex)
    return Lch(l, hypot(a, b), (atan2(b, a) * 180 / PI + 360) % 360)
}

/** The closest color that screens can show, with the same lightness and hue. */
fun fromLch(l: Double, c: Double, h: Double): String {
    val angle = h * PI / 180
    var chroma = c
    while (true) {
        val rgb = labToLinear(l, max(0.0, chroma) * cos(angle), max(0.0, chroma) * sin(angle))
        if (chroma <= 0 || rgb.all { it > -0.001 && it < 1.001 }) return toHex(rgb)
        chroma -= 0.004
    }
}

/** This much of the second color in the first. */
fun mix(from: String, to: String, part: Double): String {
    val a = toLab(from)
    val b = toLab(to)
    return toHex(labToLinear(a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part, a[2] + (b[2] - a[2]) * part))
}

private fun luminance(hex: String) = linear(hex).let { (r, g, b) -> 0.2126 * r + 0.7152 * g + 0.0722 * b }

/** From 1 for the same color up to 21 for black on white. Text needs 4.5. */
fun contrast(a: String, b: String): Double {
    val x = luminance(a)
    val y = luminance(b)
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)
}

/** Whether light text is the easiest to read on this. */
fun isDark(hex: String) = contrast(hex, "#ffffff") > contrast(hex, "#000000")

/** This color, or if that is hard to read a lighter or darker shade of it. */
fun readable(color: String, background: String, least: Double): String {
    if (contrast(color, background) >= least) return color
    val (l, c, h) = toLch(color)
    val step = if (isDark(background)) 0.01 else -0.01
    var lightness = l + step
    while (lightness > 0 && lightness < 1) {
        val shade = fromLch(lightness, c, h)
        if (contrast(shade, background) >= least) return shade
        lightness += step
    }
    return if (step > 0) "#ffffff" else "#000000"
}
