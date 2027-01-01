// What the drawings are made with. Everything ends up as plain paths in one of a few
// shades, so that the website and the Android app only have to fill those.

const round = (value) => +value.toFixed(1)

/** Every command of a path with absolute numbers, moved along with `to`. */
function moved(d, { a, b, c, e, f, g }) {
  const at = (x, y) => [round(a * x + c * y + f), round(b * x + e * y + g)]
  const size = Math.hypot(a, b), turn = (Math.atan2(b, a) * 180) / Math.PI, mirrored = a * e - b * c < 0
  const SIZES = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 }
  let out = '', x = 0, y = 0, left = 0, top = 0
  for (const [, letter, rest] of d.matchAll(/([a-zA-Z])([^a-zA-Z]*)/g)) {
    const command = letter.toUpperCase(), relative = letter !== command
    const numbers = (rest.match(/-?(\d*\.\d+|\d+)/g) ?? []).map(Number), count = SIZES[command]
    if (!count) { out += 'Z'; [x, y] = [left, top]; continue }
    for (let i = 0; i < numbers.length; i += count) {
      const part = numbers.slice(i, i + count), [dx, dy] = relative ? [x, y] : [0, 0]
      if (command === 'H' || command === 'V') {
        if (command === 'H') x = part[0] + dx
        else y = part[0] + dy
        out += 'L' + at(x, y).join(' ')
      } else if (command === 'A') {
        ;[x, y] = [part[5] + dx, part[6] + dy]
        out += 'A' + [round(part[0] * size), round(part[1] * size), round(mirrored ? -part[2] + turn : part[2] + turn), part[3], mirrored ? 1 - part[4] : part[4], ...at(x, y)].join(' ')
      } else {
        const points = []
        for (let j = 0; j < count; j += 2) points.push(...at(part[j] + dx, part[j + 1] + dy))
        ;[x, y] = [part[count - 2] + dx, part[count - 1] + dy]
        const first = command === 'M' && i === 0
        if (first) [left, top] = [x, y]
        out += (command === 'M' && !first ? 'L' : command) + points.join(' ')
      }
    }
  }
  return out.replaceAll(' -', '-')
}

export class Drawing {
  shapes = []
  to = { a: 1, b: 0, c: 0, e: 1, f: 0, g: 0 }
  seed = 7

  /** From 0 to 1, and the same each time. */
  random() {
    this.seed = (this.seed * 16807) % 2147483647
    return (this.seed % 10000) / 10000
  }
  between = (low, high) => low + this.random() * (high - low)
  pick = (list) => list[Math.floor(this.random() * list.length)]

  path(shade, d, opacity = 1, width = 0) {
    const path = moved(d, this.to)
    const stroke = round(width * Math.hypot(this.to.a, this.to.b))
    const last = this.shapes.at(-1)
    // Together where it makes no difference.
    if (last && last[0] === shade && last[2] === opacity && last[3] === stroke && opacity === 1) last[1] += path
    else this.shapes.push([shade, path, opacity, stroke])
    return this
  }
  line = (shade, d, width = 4, opacity = 1) => this.path(shade, d, opacity, width)
  rect(shade, x, y, w, h, r = 0, opacity = 1) {
    return this.path(shade, r ? `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z` : `M${x} ${y}h${w}v${h}h${-w}z`, opacity)
  }
  dot = (shade, x, y, r, opacity = 1) => this.path(shade, `M${x - r} ${y}a${r} ${r} 0 1 1 ${2 * r} 0a${r} ${r} 0 1 1 ${-2 * r} 0z`, opacity)
  oval = (shade, x, y, rx, ry, opacity = 1) => this.path(shade, `M${x - rx} ${y}a${rx} ${ry} 0 1 1 ${2 * rx} 0a${rx} ${ry} 0 1 1 ${-2 * rx} 0z`, opacity)
  ring = (shade, x, y, r, width, opacity = 1) => this.path(shade, `M${x - r} ${y}a${r} ${r} 0 1 1 ${2 * r} 0a${r} ${r} 0 1 1 ${-2 * r} 0z`, opacity, width)

  at(x, y, draw, { turn = 0, size = 1, flip = false } = {}) {
    const before = this.to, angle = (turn * Math.PI) / 180, cos = Math.cos(angle) * size, sin = Math.sin(angle) * size, side = flip ? -1 : 1
    const m = { a: cos * side, b: sin * side, c: -sin, e: cos, f: x, g: y }
    this.to = {
      a: before.a * m.a + before.c * m.b, b: before.b * m.a + before.e * m.b, c: before.a * m.c + before.c * m.e, e: before.b * m.c + before.e * m.e,
      f: before.a * m.f + before.c * m.g + before.f, g: before.b * m.f + before.e * m.g + before.g,
    }
    draw(this)
    this.to = before
    return this
  }
  sun = (x, y, r, shade = 'glow') => this.dot(shade, x, y, r * 2.3, 0.16).dot(shade, x, y, r * 1.6, 0.3).dot(shade, x, y, r)
  star = (shade, x, y, r, opacity = 1) => this.path(shade, `M${x} ${y - r}Q${x + r * 0.14} ${y - r * 0.14} ${x + r} ${y}Q${x + r * 0.14} ${y + r * 0.14} ${x} ${y + r}Q${x - r * 0.14} ${y + r * 0.14} ${x - r} ${y}Q${x - r * 0.14} ${y - r * 0.14} ${x} ${y - r}Z`, opacity)
  cloud = (shade, x, y, size = 1, opacity = 1) => this.at(x, y, (d) => d.path(shade, 'M-46 0a17 17 0 0 1 4-33a25 25 0 0 1 47-9a19 19 0 0 1 31 12a15 15 0 0 1 8 30z', opacity), { size })
  /** How high that land is somewhere, to put things on it. */
  height(heights, x) {
    const step = 1600 / (heights.length - 1), i = Math.max(0, Math.min(heights.length - 2, Math.floor(x / step)))
    let low = 0, high = 1
    for (let n = 0; n < 20; n++) {
      const t = (low + high) / 2
      if (1.5 * t * (1 - t) + t ** 3 < x / step - i) low = t
      else high = t
    }
    return heights[i] + (heights[i + 1] - heights[i]) * (3 * low ** 2 - 2 * low ** 3)
  }
  /** Land from side to side, through points at equal distances. */
  land(shade, heights, opacity = 1) {
    const step = 1600 / (heights.length - 1)
    let d = `M0 ${heights[0]}`
    for (let i = 1; i < heights.length; i++) d += `C${(i - 0.5) * step} ${heights[i - 1]} ${(i - 0.5) * step} ${heights[i]} ${i * step} ${heights[i]}`
    return this.path(shade, d + 'V200H0Z', opacity)
  }
}
