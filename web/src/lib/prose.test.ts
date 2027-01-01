import { expect, test } from 'vitest'
import cases from '../../../tests/markdown.json'
import { blocksOf, continueList, hasLink, inlineOf, linkOver, partsOf, shortUrl, summaryOf, toggleBox, toggleStars, type Edit, type Inline } from './prose'

test('finds lists in text', () => {
  expect(blocksOf('Bring:\n\n- tent\n  * pegs\n- [ ] map\n- [x] stove\n1. Go\n\nThanks')).toEqual([
    { kind: 'text', text: 'Bring:\n' },
    { kind: 'item', text: 'tent', marker: '•', depth: 0, line: 2 },
    { kind: 'item', text: 'pegs', marker: '•', depth: 1, line: 3 },
    { kind: 'item', text: 'map', marker: '•', depth: 0, line: 4, done: false },
    { kind: 'item', text: 'stove', marker: '•', depth: 0, line: 5, done: true },
    { kind: 'item', text: 'Go', marker: '1.', depth: 0, line: 6 },
    { kind: 'text', text: '\nThanks' },
  ])
})

test('leaves other text alone', () => {
  for (const text of ['', 'One\n\nTwo', '-5 degrees', '- ', '#tag', '2026. was a year'.replace('. ', '.'), '1.5 liters']) expect(blocksOf(text)).toEqual([{ kind: 'text', text }])
})

test('understands Markdown like the Android app does', () => {
  const inline = (parts: Inline[]): string => parts.map((part) => {
    if (part.kind === 'text') return part.text
    if (part.kind === 'code') return `<code>${part.text}</code>`
    if (part.kind === 'link') return `<a ${part.url}>${part.parts ? inline(part.parts) : part.url}</a>`
    const tag = { bold: 'b', italic: 'i', struck: 's' }[part.kind]
    return `<${tag}>${inline(part.parts)}</${tag}>`
  }).join('')
  const show = (text: string) => blocksOf(text).map((block) => {
    if (block.kind === 'rule') return '<hr>'
    if (block.kind === 'code') return `<pre>${block.text}</pre>`
    const shown = inline(inlineOf(block.text))
    const tag = { text: '', quote: 'quote', item: 'li', heading: block.kind === 'heading' ? `h${block.level}` : '' }[block.kind]
    return tag ? `<${tag}>${shown}</${tag}>` : shown
  }).join('')
  for (const [text, shown] of cases) expect(show(text), text).toBe(shown)
})

test('does not take long for text without an end', () => {
  for (const piece of ['**a ', '*a ', '`a ', '[a', '_a ', '~~a ', '* **a', 'https://']) {
    const started = performance.now()
    inlineOf(piece.repeat(20_000 / piece.length))
    expect(performance.now() - started, piece).toBeLessThan(1000)
  }
  const started = performance.now()
  blocksOf(`# a${' '.repeat(20_000)}b`)
  inlineOf(`a ${'*'.repeat(20_000)}`)
  expect(performance.now() - started).toBeLessThan(200)
})

test('sums up a description', () => {
  expect(summaryOf('')).toBe('')
  expect(summaryOf('---\n\n## **Big** [plans](https://example.com)\nmore')).toBe('Big plans')
  expect(summaryOf('- [ ] `milk`')).toBe('milk')
  expect(summaryOf('```\na **b**\n```')).toBe('a **b**')
})

test('checks boxes on their line', () => {
  expect(toggleBox('- [ ] a\n- [ ] b [ ]', 1)).toBe('- [ ] a\n- [x] b [ ]')
  expect(toggleBox('- [X] a', 0)).toBe('- [ ] a')
})

test('continues and ends lists', () => {
  expect(continueList('Text')).toBeNull()
  expect(continueList('- a')).toEqual({ remove: 0, insert: '\n- ' })
  expect(continueList('x\n  9. a')).toEqual({ remove: 0, insert: '\n  10. ' })
  expect(continueList('- [x] a')).toEqual({ remove: 0, insert: '\n- [ ] ' })
  expect(continueList('- a\n- ')).toEqual({ remove: 2, insert: '' })
})

test('shortens only long addresses', () => {
  expect(shortUrl('https://example.com/boxes')).toBe('https://example.com/boxes')
  expect(shortUrl(`https://www.example.com/${'a'.repeat(80)}`)).toBe(`example.com/${'a'.repeat(33)}…`)
})

test('finds addresses in text', () => {
  expect(partsOf('Read https://example.com/a?b=1, then (http://example.org).')).toEqual(['Read ', 'https://example.com/a?b=1', ', then (', 'http://example.org', ').'])
  expect(hasLink('https://example.com')).toBe(true)
  for (const plain of ['Call mom', 'javascript:alert(1)', 'http:// is not one', '']) expect(hasLink(plain)).toBe(false)
})

/** With `|` around what is selected, or once for the cursor. */
function edited(text: string, change: (text: string, start: number, end: number) => Edit | null) {
  const [a, b, c] = text.split('|')
  const plain = a + b + (c ?? ''), start = a.length, end = c === undefined ? start : start + b.length
  const edit = change(plain, start, end)
  if (!edit) return null
  const next = plain.slice(0, edit.from) + edit.insert + plain.slice(edit.to)
  return edit.start === edit.end ? `${next.slice(0, edit.start)}|${next.slice(edit.start)}` : `${next.slice(0, edit.start)}|${next.slice(edit.start, edit.end)}|${next.slice(edit.end)}`
}

test('stars around what is selected come and go', () => {
  const bold = (text: string) => edited(text, (...at) => toggleStars(...at, 2)), italic = (text: string) => edited(text, (...at) => toggleStars(...at, 1))
  expect(bold('a |word| b')).toBe('a **|word|** b')
  expect(bold('a **|word|** b')).toBe('a |word| b')
  expect(bold('a| word |b')).toBe('a **|word|** b')
  expect(italic('|word|')).toBe('*|word|*')
  expect(italic('**word|**')).toBe('**word*|***')
  expect(italic('*|word|*')).toBe('|word|')
  expect(italic('**|word|**')).toBe('***|word|***')
  expect(italic('***|word|***')).toBe('**|word|**')
  expect(bold('***|word|***')).toBe('*|word|*')
  // Each line by itself, and after the mark of a list.
  expect(bold('|one\ntwo|')).toBe('|**one**\n**two**|')
  expect(bold('|**one**\n**two**|')).toBe('|one\ntwo|')
  expect(bold('|**one**\ntwo|')).toBe('|**one**\n**two**|')
  expect(italic('|- [ ] one\n\n2. two|')).toBe('|- [ ] *one*\n\n2. *two*|')
  expect(bold('|- one|')).toBe('|- **one**|')
  // Typing goes on within them, and after them once it's done.
  expect(bold('a |')).toBe('a **|**')
  expect(bold('a **|**')).toBe('a |')
  expect(bold('a **word|**')).toBe('a **word**|')
})

test('an address over words makes those a link', () => {
  const paste = (text: string, url: string) => edited(text, (...at) => linkOver(...at, url))
  expect(paste('see |the map| now', ' https://example.com/a?b=c\n')).toBe('see [the map](https://example.com/a?b=c)| now')
  for (const [text, url] of [['see |', 'https://example.com'], ['|the map|', 'not a link'], ['|https://old.example|', 'https://example.com'], ['|two\nlines|', 'https://example.com'], ['|the map|', 'https://example.com and more']]) expect(paste(text, url)).toBe(null)
})
