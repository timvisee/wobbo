// Draws a link as QR code, so that nothing about it has to leave the device. Only
// what links need: bytes, with the medium correction that survives a bad camera.

/** For each version: bytes for correction in a block, and the number of blocks. */
const BLOCKS = [[10, 1], [16, 1], [26, 1], [18, 2], [24, 2], [16, 4], [18, 4], [22, 4], [22, 5], [26, 5], [30, 5], [22, 8], [22, 9], [24, 9], [24, 10], [28, 10], [28, 11], [26, 13], [26, 14], [26, 16]]

const bit = (value: number, i: number) => ((value >>> i) & 1) === 1

/** Multiplies in the field that the correction uses. */
function times(a: number, b: number): number {
  let result = 0
  for (let i = 7; i >= 0; i--) result = (result << 1) ^ ((result >>> 7) * 0x11d) ^ (bit(b, i) ? a : 0)
  return result
}

function correction(data: number[], length: number): number[] {
  const divisor = [...Array(length - 1).fill(0), 1] as number[]
  let root = 1
  for (let i = 0; i < length; i++, root = times(root, 2)) for (let j = 0; j < length; j++) divisor[j] = times(divisor[j], root) ^ (divisor[j + 1] ?? 0)
  const rest = Array(length).fill(0) as number[]
  for (const byte of data) {
    const factor = byte ^ rest.shift()!
    rest.push(0)
    divisor.forEach((value, i) => (rest[i] ^= times(value, factor)))
  }
  return rest
}

/** Where the small squares go, apart from the corners. */
function alignments(version: number): number[] {
  if (version === 1) return []
  const count = Math.floor(version / 7) + 2
  const step = Math.ceil((version * 4 + 4) / (count * 2 - 2)) * 2
  return [6, ...Array.from({ length: count - 1 }, (_, i) => version * 4 + 10 - (count - 2 - i) * step)]
}

/** How many squares are for data and correction. */
function room(version: number): number {
  let result = (16 * version + 128) * version + 64
  if (version >= 2) {
    const count = Math.floor(version / 7) + 2
    result -= (25 * count - 10) * count - 55
    if (version >= 7) result -= 36
  }
  return result
}

const MASKS: ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0,
  (_, y) => y % 2 === 0,
  (x) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
]

/** How hard it would be to read, lower is better. */
function penalty(dark: boolean[][]): number {
  const size = dark.length
  let result = 0
  for (const at of [(a: number, b: number) => dark[a][b], (a: number, b: number) => dark[b][a]]) {
    for (let a = 0; a < size; a++) {
      let line = ''
      for (let b = 0; b < size; b++) line += at(a, b) ? '1' : '0'
      for (const [run] of line.matchAll(/0{5,}|1{5,}/g)) result += run.length - 2
      // Looks like the squares in the corners.
      result += 40 * [...`0000${line}0000`.matchAll(/(?=00001011101|10111010000)/g)].length
    }
  }
  let count = 0
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (dark[y][x]) count++
      if (y && x && dark[y][x] === dark[y - 1][x] && dark[y][x] === dark[y][x - 1] && dark[y][x] === dark[y - 1][x - 1]) result += 3
    }
  }
  return result + 10 * Math.floor(Math.abs((count * 20) / (size * size) - 10))
}

/** The rows of a QR code, where true is dark. Null when the text is too long for one that is easy to scan. */
export function qr(text: string): boolean[][] | null {
  const bytes = [...new TextEncoder().encode(text)]
  const capacity = (version: number) => (room(version) >>> 3) - BLOCKS[version - 1][0] * BLOCKS[version - 1][1]
  const version = BLOCKS.findIndex((_, i) => 4 + (i + 1 < 10 ? 8 : 16) + bytes.length * 8 <= capacity(i + 1) * 8) + 1
  if (!version) return null

  // The text, filled up to the size of this version.
  let bits = '0100' + bytes.length.toString(2).padStart(version < 10 ? 8 : 16, '0') + bytes.map((byte) => byte.toString(2).padStart(8, '0')).join('')
  bits += '0'.repeat(Math.min(4, capacity(version) * 8 - bits.length))
  bits += '0'.repeat((8 - (bits.length % 8)) % 8)
  const data = bits.match(/.{8}/g)!.map((byte) => parseInt(byte, 2))
  for (let pad = 0xec; data.length < capacity(version); pad ^= 0xec ^ 0x11) data.push(pad)

  // Divided in blocks that take turns, so that a stain never hides all of one.
  const [length, count] = BLOCKS[version - 1]
  const total = room(version) >>> 3
  const short = count - (total % count)
  const blocks = Array.from({ length: count }, (_, i) => data.splice(0, Math.floor(total / count) - length + (i < short ? 0 : 1)))
  const extra = blocks.map((block) => correction(block, length))
  const mixed: number[] = []
  for (const part of [blocks, extra]) for (let i = 0; i < Math.max(...part.map((block) => block.length)); i++) for (const block of part) if (i < block.length) mixed.push(block[i])

  const size = version * 4 + 17
  const dark = Array.from({ length: size }, () => Array(size).fill(false) as boolean[])
  const fixed = Array.from({ length: size }, () => Array(size).fill(false) as boolean[])
  const set = (x: number, y: number, on: boolean) => {
    if (x < 0 || y < 0 || x >= size || y >= size) return
    dark[y][x] = on
    fixed[y][x] = true
  }
  const square = (cx: number, cy: number, radius: number, light: number[]) => {
    for (let dy = -radius; dy <= radius; dy++) for (let dx = -radius; dx <= radius; dx++) set(cx + dx, cy + dy, !light.includes(Math.max(Math.abs(dx), Math.abs(dy))))
  }
  for (let i = 0; i < size; i++) {
    set(6, i, i % 2 === 0)
    set(i, 6, i % 2 === 0)
  }
  for (const [x, y] of [[3, 3], [size - 4, 3], [3, size - 4]]) square(x, y, 4, [2, 4])
  const places = alignments(version)
  for (const x of places) for (const y of places) if (!((x === 6 && (y === 6 || y === size - 7)) || (x === size - 7 && y === 6))) square(x, y, 2, [1])
  if (version >= 7) {
    let rest = version
    for (let i = 0; i < 12; i++) rest = (rest << 1) ^ ((rest >>> 11) * 0x1f25)
    const value = (version << 12) | rest
    for (let i = 0; i < 18; i++) {
      set(size - 11 + (i % 3), Math.floor(i / 3), bit(value, i))
      set(Math.floor(i / 3), size - 11 + (i % 3), bit(value, i))
    }
  }
  const describe = (mask: number) => {
    // Zero stands for medium correction.
    let rest = mask
    for (let i = 0; i < 10; i++) rest = (rest << 1) ^ ((rest >>> 9) * 0x537)
    const value = ((mask << 10) | rest) ^ 0x5412
    for (let i = 0; i < 15; i++) {
      if (i < 8) set(size - 1 - i, 8, bit(value, i))
      else set(8, size - 15 + i, bit(value, i))
      if (i < 6) set(8, i, bit(value, i))
      else if (i < 8) set(8, i + 1, bit(value, i))
      else set(i === 8 ? 7 : 14 - i, 8, bit(value, i))
    }
    set(8, size - 8, true)
  }
  describe(0)

  // In columns of two, up and down again, from right to left.
  let i = 0
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5
    for (let step = 0; step < size; step++) {
      const y = ((right + 1) & 2) === 0 ? size - 1 - step : step
      for (const x of [right, right - 1]) if (!fixed[y][x] && i < mixed.length * 8) dark[y][x] = bit(mixed[i >>> 3], 7 - (i++ & 7))
    }
  }

  const flip = (mask: number) => {
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) if (!fixed[y][x] && MASKS[mask](x, y)) dark[y][x] = !dark[y][x]
  }
  const score = (mask: number) => {
    describe(mask)
    flip(mask)
    const result = penalty(dark)
    flip(mask)
    return result
  }
  const scores = MASKS.map((_, mask) => score(mask))
  const best = scores.indexOf(Math.min(...scores))
  describe(best)
  flip(best)
  return dark
}

/** As the outline of an SVG with squares of one, without the quiet space around it. */
export const outline = (rows: boolean[][]) => rows.map((row, y) => row.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : '')).join('')).join('')
