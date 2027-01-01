// Just enough color math to derive colors that go together and can be read, see
// `web/src/lib/color.ts`. Based on OKLCH, in which equal steps look equal.

import Foundation

/** Lightness, chroma and hue. */
struct Lch { let l: Double, c: Double, h: Double }

public func isHex(_ text: String?) -> Bool {
    guard let text, text.utf8.count == 7, text.first == "#" else { return false }
    return text.dropFirst().allSatisfy { $0.isASCII && $0.isHexDigit }
}

private typealias Three = (Double, Double, Double)

private func linear(_ hex: String) -> Three {
    let value = UInt32(hex.dropFirst(), radix: 16) ?? 0
    func part(_ shift: UInt32) -> Double {
        let it = Double(value >> shift & 0xff) / 255
        return it <= 0.04045 ? it / 12.92 : pow((it + 0.055) / 1.055, 2.4)
    }
    return (part(16), part(8), part(0))
}

private func toLab(_ hex: String) -> Three {
    let (r, g, b) = linear(hex)
    let l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    let m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    let s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return (0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s)
}

private func labToLinear(_ lightness: Double, _ a: Double, _ b: Double) -> Three {
    let l = pow(lightness + 0.3963377774 * a + 0.2158037573 * b, 3)
    let m = pow(lightness - 0.1055613458 * a - 0.0638541728 * b, 3)
    let s = pow(lightness - 0.0894841775 * a - 1.291485548 * b, 3)
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)
}

private func toHex(_ rgb: Three) -> String {
    func part(_ value: Double) -> Int {
        let it = min(1, max(0, value))
        return Int(((it <= 0.0031308 ? it * 12.92 : 1.055 * pow(it, 1 / 2.4) - 0.055) * 255).rounded())
    }
    return String(format: "#%02x%02x%02x", part(rgb.0), part(rgb.1), part(rgb.2))
}

func toLch(_ hex: String) -> Lch {
    let (l, a, b) = toLab(hex)
    return Lch(l: l, c: hypot(a, b), h: (atan2(b, a) * 180 / .pi + 360).truncatingRemainder(dividingBy: 360))
}

/** The closest color that screens can show, with the same lightness and hue. */
func fromLch(_ l: Double, _ c: Double, _ h: Double) -> String {
    let angle = h * .pi / 180
    var chroma = c
    while true {
        let rgb = labToLinear(l, max(0, chroma) * cos(angle), max(0, chroma) * sin(angle))
        if chroma <= 0 || [rgb.0, rgb.1, rgb.2].allSatisfy({ $0 > -0.001 && $0 < 1.001 }) { return toHex(rgb) }
        chroma -= 0.004
    }
}

/** This much of the second color in the first. */
public func mix(_ from: String, _ to: String, _ part: Double) -> String {
    let a = toLab(from), b = toLab(to)
    return toHex(labToLinear(a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part, a.2 + (b.2 - a.2) * part))
}

private func luminance(_ hex: String) -> Double {
    let (r, g, b) = linear(hex)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** From 1 for the same color up to 21 for black on white. Text needs 4.5. */
public func contrast(_ a: String, _ b: String) -> Double {
    let x = luminance(a), y = luminance(b)
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)
}

/** Whether light text is the easiest to read on this. */
public func isDark(_ hex: String) -> Bool { contrast(hex, "#ffffff") > contrast(hex, "#000000") }

/** This color, or if that is hard to read a lighter or darker shade of it. */
public func readable(_ color: String, on background: String, _ least: Double) -> String {
    if contrast(color, background) >= least { return color }
    let lch = toLch(color), step = isDark(background) ? 0.01 : -0.01
    var lightness = lch.l + step
    while lightness > 0, lightness < 1 {
        let shade = fromLch(lightness, lch.c, lch.h)
        if contrast(shade, background) >= least { return shade }
        lightness += step
    }
    return step > 0 ? "#ffffff" : "#000000"
}
