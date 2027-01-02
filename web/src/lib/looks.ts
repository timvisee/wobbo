// How a project can look: a tint, a header and an emoji. Everyone in the project
// sees the same.

import names from './header-names.json'

export interface Look {
  /** Color for the background. */
  tint?: string | null
  /** One of `HEADERS`, or `image` for a picture. */
  header?: string | null
  /** The picture to use as header. */
  image?: string | null
  /** Which part of the picture to show, from 0 for the top to 100. */
  position?: number
  /** Shown instead of the dot. */
  emoji?: string | null
}

/** Drawings, see `HeaderArt.svelte`. */
export const HEADERS: { name: string; title: string; group: string; words: string }[] = names
/** To choose from right away. */
export const SOME_HEADERS = ['hills', 'waves', 'garden', 'kitchen', 'work', 'confetti', 'ribbons']
export const titleOf = (header: string) => HEADERS.find(({ name }) => name === header)?.title ?? 'Header'
export const isDrawing = (name: string | null | undefined): name is string => HEADERS.some((header) => header.name === name)
/** Those with every word in their name or what they are about. */
export function findHeaders(text: string) {
  const wanted = text.split(/\s+/).filter(Boolean)
  return HEADERS.filter(({ title, group, words }) => {
    const all = `${title} ${group} ${words}`.toLowerCase().split(/[\s-]+/)
    return wanted.every((part) => all.some((word) => word.startsWith(part)))
  })
}

export const EMOJI = ['🏡', '🍳', '🌱', '🛒', '✈️', '🎉', '🎁', '📚', '💼', '💻', '🎨', '🎵', '⚽', '🚲', '🐾', '❤️']

/** Hue and strength for each color. The lightness is always the same, so that text stays readable. */
const TINTS: Record<string, [number, number]> = {
  gray: [258, 0.35], red: [23, 1], orange: [53, 1], yellow: [88, 1.1], green: [143, 1], teal: [184, 1], blue: [255, 1], purple: [298, 1], pink: [348, 1], brown: [66, 0.7],
}
/** Attributes for an element to give what is in it the tint, see `app.css`. */
export function tintOf(look: Look | null | undefined): { 'data-tint'?: string; style?: string } {
  const tint = TINTS[look?.tint ?? '']
  return tint ? { 'data-tint': look!.tint!, style: `--look-hue: ${tint[0]}; --look-tint: ${tint[1]}` } : {}
}

/** Without the picture, which stays with its project. */
export function withoutImage(look: Look | null | undefined): Look | undefined {
  if (!look) return undefined
  const { tint, header, emoji } = look
  const plain = { ...(tint && { tint }), ...(header && header !== 'image' && { header }), ...(emoji && { emoji }) }
  return Object.keys(plain).length ? plain : undefined
}

/** The first emoji in a text. */
export function findEmoji(text: string): string | null {
  const parts = 'Segmenter' in Intl ? [...new Intl.Segmenter().segment(text)].map(({ segment }) => segment) : [text.trim()]
  return parts.find((part) => /\p{Extended_Pictographic}|\p{Regional_Indicator}/u.test(part) && !/[\p{L}\p{N}\s]/u.test(part)) ?? null
}

/** Leave out what a camera or browser adds to a JPEG, such as where it was taken. */
export function stripJpeg(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const parts = [bytes.subarray(0, 2)]
  let at = 2
  while (at + 4 <= bytes.length && bytes[at] === 0xff && bytes[at + 1] !== 0xda) {
    const marker = bytes[at + 1]
    const end = at + 2 + bytes[at + 2] * 256 + bytes[at + 3]
    // Keep how to read it, and its colors.
    const extra = (marker >= 0xe0 && marker <= 0xef && marker !== 0xe0 && marker !== 0xe2 && marker !== 0xee) || marker === 0xfe
    if (!extra) parts.push(bytes.subarray(at, end))
    at = end
  }
  parts.push(bytes.subarray(at))
  const result = new Uint8Array(parts.reduce((length, part) => length + part.length, 0))
  let offset = 0
  for (const part of parts) {
    result.set(part, offset)
    offset += part.length
  }
  return result
}

/** Only what someone changed since `before`, in how it looks `now`. */
export function mergeLook(before: Look, mine: Look, now: Look): Look {
  const { header, image, position } = before
  const sameHeader = mine.header === header && mine.image === image && mine.position === position
  return {
    ...(sameHeader ? now : mine),
    tint: mine.tint === before.tint ? now.tint : mine.tint,
    emoji: mine.emoji === before.emoji ? now.emoji : mine.emoji,
  }
}
