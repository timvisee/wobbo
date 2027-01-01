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

export function readEmoji(data: string): EmojiGroup[] {
  const groups: EmojiGroup[] = []
  for (const line of data.split('\n')) {
    if (line.startsWith('# ')) groups.push({ name: line.slice(2), emoji: [] })
    else {
      const at = line.indexOf(' ')
      const [name, more = ''] = line.slice(at + 1).split('|')
      groups.at(-1)!.emoji.push({ emoji: line.slice(0, at), name, words: fold(`${name} ${more}`).split(/[^\p{L}\p{N}]+/u) })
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
