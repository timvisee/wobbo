// Finds emoji by their name. The list is large, so it's only loaded for who looks for one.

import { fold } from './fold'
import { findEmoji } from './looks'

export interface Emoji {
  emoji: string
  name: string
  /** Everything to find it by. */
  words: string[]
}
export interface EmojiGroup {
  name: string
  emoji: Emoji[]
}

/** Whether this device has a picture of it, instead of an empty box or its separate parts. */
function makeCheck(): (emoji: string) => boolean {
  const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true })
  if (!context) return () => false
  context.canvas.width = context.canvas.height = 24
  context.font = '16px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif'
  context.textBaseline = 'top'
  const { width } = context.measureText('😀')
  return (emoji) => {
    if (context.measureText(emoji).width > width * 1.3) return false
    context.clearRect(0, 0, 24, 24)
    context.fillText(emoji, 0, 2)
    const { data } = context.getImageData(0, 0, 24, 24)
    // The box is in the color of text.
    for (let i = 0; i < data.length; i += 4) if (data[i + 3] > 100 && Math.max(data[i], data[i + 1], data[i + 2]) > 60) return true
    return false
  }
}

/** Leaves out the newest ones that can't be shown here. */
export function readEmoji(data: string, canShow = makeCheck()): EmojiGroup[] {
  const groups: EmojiGroup[] = []
  for (const line of data.split('\n')) {
    if (line.startsWith('# ')) groups.push({ name: line.slice(2), emoji: [] })
    else {
      const isNew = line.startsWith('+')
      const at = line.indexOf(' ')
      const emoji = line.slice(isNew ? 1 : 0, at)
      if (isNew && !canShow(emoji)) continue
      const [name, more = ''] = line.slice(at + 1).split('|')
      groups.at(-1)!.emoji.push({ emoji, name, words: fold(`${name} ${more}`).split(/[^\p{L}\p{N}]+/u) })
    }
  }
  return groups
}

/** Those with every word, by name first. Also finds one that is typed or pasted. */
export function searchEmoji(groups: EmojiGroup[], text: string): Emoji[] {
  const typed = findEmoji(text)
  const all = groups.flatMap(({ emoji }) => emoji)
  if (typed) return [all.find(({ emoji }) => emoji === typed) ?? { emoji: typed, name: 'This one', words: [] }]
  const wanted = fold(text).split(/\s+/).filter(Boolean)
  const found = all.filter(({ words }) => wanted.every((part) => words.some((word) => word.startsWith(part))))
  const score = ({ name }: Emoji) => (fold(name) === wanted.join(' ') ? 0 : wanted.every((part) => fold(name).split(/\W+/).includes(part)) ? 1 : wanted.every((part) => fold(name).includes(part)) ? 2 : 3)
  return found.map((emoji) => [score(emoji), emoji] as const).sort((a, b) => a[0] - b[0]).map(([, emoji]) => emoji)
}
