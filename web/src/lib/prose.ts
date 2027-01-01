// Descriptions and comments are plain text, with the Markdown that people type most:
// lists, headings, quotes, code, and bold and such within a line. Everything else stays
// as it was typed. The Android app does the same, see `tests/markdown.json`.

export type Block =
  | { kind: 'text' | 'quote' | 'code'; text: string }
  | { kind: 'heading'; text: string; level: number }
  | { kind: 'rule' }
  /** `line` is where it is in the text. `done` is only there for checkboxes. */
  | { kind: 'item'; text: string; marker: string; depth: number; line: number; done?: boolean }

const ITEM = /^(\s*)([-*•]|\d{1,3}[.)])\s+(?:\[([ xX])\]\s+)?(\S.*)$/
const HEADING = /^(#{1,6})\s+(\S.*)$/
const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/
const QUOTE = /^ {0,3}> ?(.*)$/
const FENCE = /^ {0,3}```[^`]*$/

/** Cuts text up in list items, headings and such, and everything between them. */
export function blocksOf(text: string): Block[] {
  const blocks: Block[] = []
  /** The code that this is in, until the line that ends it. */
  let code: string[] | undefined
  const endCode = () => {
    if (code) blocks.push({ kind: 'code', text: code.join('\n') })
    code = undefined
  }
  /** Lines of the same kind belong together. */
  const add = (kind: 'text' | 'quote', content: string) => {
    const last = blocks.at(-1)
    if (last?.kind === kind) last.text += `\n${content}`
    else blocks.push({ kind, text: content })
  }
  text.split('\n').forEach((content, line) => {
    if (FENCE.test(content)) return code ? endCode() : void (code = [])
    if (code) return void code.push(content)
    if (RULE.test(content)) return void blocks.push({ kind: 'rule' })
    const [, marks, title] = HEADING.exec(content) ?? []
    if (title) return void blocks.push({ kind: 'heading', text: withoutEnd(title), level: marks.length })
    const quote = QUOTE.exec(content)
    if (quote) return add('quote', quote[1])
    const [, indent, marker, box, item] = ITEM.exec(content) ?? []
    if (!item) return add('text', content)
    const depth = Math.min(4, Math.floor(indent.replaceAll('\t', '  ').length / 2))
    blocks.push({ kind: 'item', text: item, marker: /\d/.test(marker) ? marker : '•', depth, line, ...(box && { done: box !== ' ' }) })
  })
  endCode()
  return blocks
}

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'bold'; parts: Inline[] }
  | { kind: 'italic'; parts: Inline[] }
  | { kind: 'struck'; parts: Inline[] }
  /** An address that was typed as such has no `parts`. */
  | { kind: 'link'; url: string; parts?: Inline[] }

// What comes first wins, and of those at the same place the one that is first in here.
// How long they can be is limited, as looking for an end that isn't there takes long.
const INLINE = new RegExp([
  String.raw`\\(?<escaped>[\\${'`'}*_~\[\]#>+.)-])`,
  '(?<!`)(?<ticks>`{1,3})(?!`)(?<code>[^\\n]{1,2000}?)(?<!`)\\k<ticks>(?!`)',
  // A picture is a link too, as showing it would tell its server who looks.
  String.raw`!?\[(?<label>[^\[\]\n]{1,1000})\]\((?<target>https?:\/\/(?!\))[^\s()<>]*(?:\([^\s()<>]*\)[^\s()<>]*){0,20})\)`,
  String.raw`(?<url>https?:\/\/[^\s<>"]*[^\s<>".,;:!?)\]'*~])`,
  // Just a row of stars, which would take long to find an end for from every one of them.
  String.raw`\*{4,}`,
  String.raw`\*\*(?!\s)(?<bold>[^\n]{0,1000}?[^\s])\*\*(?!\*)`,
  String.raw`(?<![\p{L}\p{N}_])__(?![\s_])(?<bold2>[^\n]{0,1000}?[^\s_])__(?![\p{L}\p{N}_])`,
  String.raw`~~(?![\s~])(?<struck>[^\n]{0,1000}?[^\s~])~~(?!~)`,
  String.raw`(?<![\p{L}\p{N}*])\*(?![\s*])(?<italic>(?:[^*\n]|\*\*[^*\n]{1,1000}\*\*){0,1000}?[^\s])\*(?![\p{L}\p{N}*])`,
  String.raw`(?<![\p{L}\p{N}_])_(?![\s_])(?<italic2>[^_\n]{0,1000}?[^\s_])_(?![\p{L}\p{N}_])`,
].join('|'), 'gu')

/** What is in a piece of text, such as bold words and links. */
export function inlineOf(text: string, links = true): Inline[] {
  const parts: Inline[] = []
  const addText = (more: string) => {
    const last = parts.at(-1)
    if (last?.kind === 'text') last.text += more
    else if (more) parts.push({ kind: 'text', text: more })
  }
  let end = 0
  for (const match of text.matchAll(INLINE)) {
    addText(text.slice(end, match.index))
    end = match.index + match[0].length
    const { escaped, code, label, target, url, bold, bold2, struck, italic, italic2 } = match.groups!
    const strong = bold ?? bold2
    const slanted = italic ?? italic2
    if (escaped) addText(escaped)
    else if (code) parts.push({ kind: 'code', text: code })
    // There are no links within a link.
    else if ((label || url) && !links) addText(match[0])
    else if (label) parts.push({ kind: 'link', url: target, parts: inlineOf(label, false) })
    else if (url) parts.push({ kind: 'link', url })
    else if (strong) parts.push({ kind: 'bold', parts: inlineOf(strong, links) })
    else if (struck) parts.push({ kind: 'struck', parts: inlineOf(struck, links) })
    else if (slanted) parts.push({ kind: 'italic', parts: inlineOf(slanted, links) })
    else addText(match[0])
  }
  addText(text.slice(end))
  return parts
}

/** Only the words, for where there is no room for more than that. */
export const plainOf = (text: string): string =>
  // Most names have none of it, and some pages go through thousands of them.
  /[\\`*_~[]/.test(text) ? plainParts(inlineOf(text)) : text
/** What a task is called, where its name can't have links and such. */
export const nameOf = ({ content }: { content: string }): string => plainOf(content)
/** Whether a name looks different from how it was typed. */
export const hasMarks = (text: string): boolean => hasLink(text) || plainOf(text) !== text
const plainParts = (parts: Inline[]): string =>
  parts.map((part) => (part.kind === 'text' || part.kind === 'code' ? part.text : part.parts ? plainParts(part.parts) : part.kind === 'link' ? part.url : '')).join('')

/** The first line of a description, for in a list. */
export function summaryOf(description: string): string {
  // Long ones can be pages, of which this only needs the start.
  const first = blocksOf(description.slice(0, 2000)).find((block) => block.kind !== 'rule' && block.text.trim())
  if (!first || first.kind === 'rule') return ''
  const line = first.text.trim().split('\n')[0]
  return first.kind === 'code' ? line : plainOf(line)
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

/** What to put in a text instead of a part of it, and what is selected then. */
export interface Edit { from: number; to: number; insert: string; start: number; end: number }

/** Titles can end with marks too. Without a pattern, as that takes long with many spaces. */
function withoutEnd(title: string): string {
  const text = title.trimEnd()
  let end = text.length
  while (text[end - 1] === '#') end--
  return end < text.length && /\s/.test(text[end - 1] ?? '') ? text.slice(0, end).trimEnd() : text
}

/** What comes before the text of a line: the mark of a list, a checkbox, a title. */
const MARKER = /^\s*(?:(?:[-*•+]|\d+[.)])\s+)?(?:\[[ xX]?\]\s+)?(?:#{1,6}\s+)?/

const stars = (text: string) => /^\*{0,3}/.exec(text)![0].length

/** Make what is selected bold (two stars) or italic (one), or not anymore. */
export function toggleStars(text: string, start: number, end: number, count: 1 | 2): Edit {
  const mark = '*'.repeat(count)
  // Stars with a space on the inside are just stars.
  while (start < end && /\s/.test(text[start])) start++
  while (end > start && /\s/.test(text[end - 1])) end--
  // Every line by itself, after what makes it part of a list. Stars only work within a line.
  const line = text.lastIndexOf('\n', start - 1) + 1
  const selected = text.slice(start, end)
  if (selected.includes('\n') || (start === line && MARKER.exec(selected)![0].length)) {
    const lines = selected.split('\n').map((each) => {
      const marker = MARKER.exec(each)![0], rest = each.slice(marker.length).trimEnd()
      const around = Math.min(stars(rest), stars([...rest].reverse().join('')))
      return { marker, rest, has: rest.length > 2 * count && (count === 2 ? around >= 2 : around % 2 === 1) }
    })
    const off = lines.every(({ rest, has }) => !rest || has)
    const insert = lines.map(({ marker, rest, has }) => marker + (!rest || (has && !off) ? rest : off ? rest.slice(count, -count) : mark + rest + mark)).join('\n')
    return { from: start, to: end, insert, start, end: start + insert.length }
  }
  const before = stars([...text.slice(Math.max(0, start - 3), start)].reverse().join(''))
  const after = stars(text.slice(end))
  const around = Math.min(before, after)
  if (count === 2 ? around >= 2 : around % 2) return { from: start - count, to: end + count, insert: text.slice(start, end), start: start - count, end: end - count }
  // Done typing it.
  if (start === end && !before && after >= count && (count === 2 || after % 2)) return { from: end, to: end, insert: '', start: end + count, end: end + count }
  return { from: start, to: end, insert: mark + text.slice(start, end) + mark, start: start + count, end: end + count }
}

/** What pasting an address over a few words does: make those a link. */
export function linkOver(text: string, start: number, end: number, pasted: string): Edit | null {
  const url = pasted.trim(), name = text.slice(start, end)
  if (!name.trim() || /[\n[\]]/.test(name) || /^https?:\/\//i.test(name.trim()) || !/^https?:\/\/[^\s<>()]+$/i.test(url)) return null
  const insert = `[${name}](${url})`
  return { from: start, to: end, insert, start: start + insert.length, end: start + insert.length }
}

function apply(field: HTMLTextAreaElement, { from, to, insert, start, end }: Edit) {
  field.setSelectionRange(from, to)
  // As in `onListEnter`, for undo.
  if (from !== to || insert) document.execCommand(insert ? 'insertText' : 'delete', false, insert)
  field.setSelectionRange(start, end)
}

/** For a field that takes Markdown: Ctrl B and I, and pasting a link over words. */
export function styles(field: HTMLTextAreaElement) {
  const onkeydown = (event: KeyboardEvent) => {
    const key = event.key.toLowerCase()
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey || event.isComposing || (key !== 'b' && key !== 'i')) return
    event.preventDefault()
    apply(field, toggleStars(field.value, field.selectionStart, field.selectionEnd, key === 'b' ? 2 : 1))
  }
  const onpaste = (event: ClipboardEvent) => {
    const edit = linkOver(field.value, field.selectionStart, field.selectionEnd, event.clipboardData?.getData('text/plain') ?? '')
    if (!edit) return
    event.preventDefault()
    apply(field, edit)
  }
  field.addEventListener('keydown', onkeydown)
  field.addEventListener('paste', onpaste)
  return () => {
    field.removeEventListener('keydown', onkeydown)
    field.removeEventListener('paste', onpaste)
  }
}
