import { expect, test } from 'vitest'
import data from './emoji-data'
import { readEmoji, searchEmoji } from './emoji'
import { EMOJI, findEmoji } from './looks'

const groups = readEmoji(data, () => true)
const all = groups.flatMap(({ emoji }) => emoji)

test('reads all emoji', () => {
  expect(groups.map(({ name }) => name)).toContain('Food and drink')
  expect(all.length).toBeGreaterThan(1500)
  expect(new Set(all.map(({ emoji }) => emoji)).size).toBe(all.length)
  // Each can be used for a project.
  expect(all.filter(({ emoji }) => findEmoji(emoji) !== emoji)).toEqual([])
  expect(EMOJI.filter((emoji) => !all.some((other) => other.emoji === emoji))).toEqual([])
})

test('leaves out new ones that can’t be shown', () => {
  expect(all.map(({ emoji }) => emoji)).toContain('🫪')
  const old = readEmoji(data, () => false).flatMap(({ emoji }) => emoji)
  expect(old.map(({ emoji }) => emoji)).not.toContain('🫪')
  expect(all.length - old.length).toBeGreaterThan(40)
})

test('finds emoji by name and by what they are about', () => {
  const find = (text: string) => searchEmoji(groups, text).map(({ emoji }) => emoji)
  expect(find('dog')[0]).toBe('🐕')
  expect(find('pizza')[0]).toBe('🍕')
  expect(find('birthd')).toContain('🎂')
  expect(find('red hea')).toContain('❤️')
  expect(find('🦖')).toEqual(['🦖'])
  expect(find('xyzzy')).toEqual([])
})
