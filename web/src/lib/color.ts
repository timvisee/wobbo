// Just enough color math to derive colors that go together and can be read.
// Based on OKLCH, in which equal steps look equal.

export type Lch = [lightness: number, chroma: number, hue: number]
type Triple = [number, number, number]

export const isHex = (text: unknown): text is string => typeof text === 'string' && /^#[0-9a-f]{6}$/i.test(text)

const linear = (hex: string) => [1, 3, 5].map((at) => {
  const value = parseInt(hex.slice(at, at + 2), 16) / 255
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
}) as Triple

function toLab(hex: string): Triple {
  const [r, g, b] = linear(hex)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ]
}

function labToLinear([lightness, a, b]: Triple): Triple {
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
}

const toHex = (rgb: Triple) => '#' + rgb.map((value) => {
  const part = Math.min(1, Math.max(0, value))
  const encoded = part <= 0.0031308 ? part * 12.92 : 1.055 * part ** (1 / 2.4) - 0.055
  return Math.round(encoded * 255).toString(16).padStart(2, '0')
}).join('')

export function toLch(hex: string): Lch {
  const [l, a, b] = toLab(hex)
  return [l, Math.hypot(a, b), ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360]
}

/** The closest color that screens can show, with the same lightness and hue. */
export function fromLch([l, c, h]: Lch): string {
  const angle = (h * Math.PI) / 180
  for (let chroma = c; ; chroma -= 0.004) {
    const rgb = labToLinear([l, Math.max(0, chroma) * Math.cos(angle), Math.max(0, chroma) * Math.sin(angle)])
    if (chroma <= 0 || rgb.every((value) => value > -0.001 && value < 1.001)) return toHex(rgb)
  }
}

/** This much of the second color in the first. */
export function mix(from: string, to: string, part: number) {
  const a = toLab(from), b = toLab(to)
  return toHex(labToLinear(a.map((value, i) => value + (b[i] - value) * part) as Triple))
}

const luminance = (hex: string) => {
  const [r, g, b] = linear(hex)
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
/** From 1 for the same color up to 21 for black on white. Text needs 4.5. */
export function contrast(a: string, b: string) {
  const x = luminance(a), y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

/** Whether light text is the easiest to read on this. */
export const isDark = (hex: string) => contrast(hex, '#ffffff') > contrast(hex, '#000000')

/** This color, or if that is hard to read a lighter or darker shade of it. */
export function readable(color: string, background: string, least: number) {
  if (contrast(color, background) >= least) return color
  const [l, c, h] = toLch(color)
  const step = isDark(background) ? 0.01 : -0.01
  for (let lightness = l + step; lightness > 0 && lightness < 1; lightness += step) {
    const shade = fromLch([lightness, c, h])
    if (contrast(shade, background) >= least) return shade
  }
  return step > 0 ? '#ffffff' : '#000000'
}
