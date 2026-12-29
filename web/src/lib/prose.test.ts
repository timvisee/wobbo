import { expect, test } from 'vitest'
import { blocksOf, continueList, hasLink, partsOf, shortUrl, toggleBox } from './prose'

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
  for (const text of ['', 'One\n\nTwo', '-5 degrees', '- ', '---', '2026. was a year'.replace('. ', '.'), '1.5 liters']) expect(blocksOf(text)).toEqual([{ kind: 'text', text }])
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
