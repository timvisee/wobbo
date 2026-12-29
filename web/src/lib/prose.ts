// Descriptions and comments are plain text. Lists that people type in them are
// shown as such, and continue while typing.

export type Block =
  | { kind: 'text'; text: string }
  /** `line` is where it is in the text. `done` is only there for checkboxes. */
  | { kind: 'item'; text: string; marker: string; depth: number; line: number; done?: boolean }

const ITEM = /^(\s*)([-*•]|\d{1,3}[.)])\s+(?:\[([ xX])\]\s+)?(.*\S.*)$/

/** Cuts text up in list items and everything between them. */
export function blocksOf(text: string): Block[] {
  const blocks: Block[] = []
  text.split('\n').forEach((content, line) => {
    const [, indent, marker, box, item] = ITEM.exec(content) ?? []
    const last = blocks.at(-1)
    if (item) {
      const depth = Math.min(4, Math.floor(indent.replaceAll('\t', '  ').length / 2))
      blocks.push({ kind: 'item', text: item, marker: /\d/.test(marker) ? marker : '•', depth, line, ...(box && { done: box !== ' ' }) })
    } else if (last?.kind === 'text') last.text += `\n${content}`
    else blocks.push({ kind: 'text', text: content })
  })
  return blocks
}

/** Checks or unchecks the box on a line. */
export const toggleBox = (text: string, line: number): string =>
  text.split('\n').map((content, i) => (i === line ? content.replace(/\[([ xX])\]/, (_, box) => (box === ' ' ? '[x]' : '[ ]')) : content)).join('\n')

const URLS = /(https?:\/\/[^\s<>"]*[^\s<>".,;:!?)\]'])/g

/** Cuts text up around the addresses in it, which are the odd parts. */
export const partsOf = (text: string): string[] => text.split(URLS)
export const hasLink = (text: string): boolean => partsOf(text).length > 1

/** Long addresses are mostly noise. The start tells where it goes. */
export const shortUrl = (url: string): string => (url.length > 60 ? `${url.replace(/^https?:\/\/(www\.)?/, '').slice(0, 45)}…` : url)

/**
 * What Enter does within a list: start the next item, or end the list on an empty one.
 * Returns what to replace before the cursor, or null when it isn't in a list.
 */
export function continueList(before: string): { remove: number; insert: string } | null {
  const line = before.slice(before.lastIndexOf('\n') + 1)
  const [, indent, marker, gap, box, item] = /^(\s*)([-*•]|\d{1,3}[.)])(\s+)(\[[ xX]\]\s+)?(.*)$/.exec(line) ?? []
  if (marker === undefined) return null
  if (!item.trim()) return { remove: line.length, insert: '' }
  const next = /\d/.test(marker) ? `${parseInt(marker) + 1}${marker.at(-1)}` : marker
  return { remove: 0, insert: `\n${indent}${next}${gap}${box ? '[ ] ' : ''}` }
}

/** For the Enter key in a text field. Returns whether it did something. */
export function onListEnter(event: KeyboardEvent): boolean {
  const field = event.currentTarget as HTMLTextAreaElement
  const { selectionStart: at, selectionEnd: end, value } = field
  if (event.key !== 'Enter' || event.isComposing || event.ctrlKey || event.metaKey || at !== end) return false
  const next = continueList(value.slice(0, at))
  if (!next) return false
  event.preventDefault()
  field.setSelectionRange(at - next.remove, at)
  // The only way that keeps undo working.
  document.execCommand(next.insert ? 'insertText' : 'delete', false, next.insert)
  return true
}
