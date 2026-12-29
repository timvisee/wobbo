import { expect, test } from 'vitest'
import { fold, startsWords } from './fold'

test('compares text without accents and capitals', () => {
  expect(fold('Café Zoë')).toBe('cafe zoe')
  expect(fold('Čaj, ÜBER')).toBe('caj, uber')
  expect(fold('日本 100%')).toBe('日本 100%')
})

test('knows the start of a word from the middle', () => {
  expect(startsWords('milk', ['mi'])).toBe(true)
  expect(startsWords('upcoming', ['mi'])).toBe(false)
  expect(startsWords('buy milk (half) @shop', ['ha', 'bu', '@sh', 'sh'])).toBe(true)
})
