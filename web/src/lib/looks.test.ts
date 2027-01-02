import { expect, test } from 'vitest'
import { findEmoji, mergeLook, stripJpeg, tintOf, withoutImage } from './looks'

test('finds one emoji', () => {
  expect(findEmoji('🏡')).toBe('🏡')
  expect(findEmoji(' x 👨‍👩‍👧 🎉')).toBe('👨‍👩‍👧')
  expect(findEmoji('🇳🇱')).toBe('🇳🇱')
  expect(findEmoji('❤️')).toBe('❤️')
  expect(findEmoji('home 1 #')).toBe(null)
  expect(findEmoji('')).toBe(null)
})

test('leaves the picture with its project', () => {
  expect(withoutImage({ tint: 'teal', header: 'image', image: 'x', position: 20, emoji: null })).toEqual({ tint: 'teal' })
  expect(withoutImage({ header: 'image', image: 'x' })).toBe(undefined)
  expect(withoutImage({ header: 'hills', emoji: '🏡' })).toEqual({ header: 'hills', emoji: '🏡' })
  expect(withoutImage(null)).toBe(undefined)
})

test('skips colors that it does not know', () => {
  expect(tintOf({ tint: 'plaid' })).toEqual({})
  expect(tintOf({ tint: 'teal' })).toMatchObject({ 'data-tint': 'teal' })
})

test('strips details from a picture', () => {
  const start = [0xff, 0xd8], jfif = [0xff, 0xe0, 0, 3, 1], exif = [0xff, 0xe1, 0, 4, 9, 9], note = [0xff, 0xfe, 0, 3, 9]
  const rest = [0xff, 0xc0, 0, 3, 5, 0xff, 0xda, 0, 2, 0xff, 0xe1, 3, 0xff, 0xd9]
  expect([...stripJpeg(new Uint8Array([...start, ...jfif, ...exif, ...note, ...rest]))]).toEqual([...start, ...jfif, ...rest])
})

test('keeps what someone else changed in a look meanwhile', () => {
  const before = { tint: 'pink', header: 'hills', image: null, position: 0, emoji: null }
  const now = { ...before, header: 'city', emoji: '🎉' }
  expect(mergeLook(before, before, now)).toEqual(now)
  expect(mergeLook(before, { ...before, tint: 'blue' }, now)).toEqual({ ...now, tint: 'blue' })
  expect(mergeLook(before, { ...before, header: 'image', image: 'x', position: 20 }, now)).toEqual({ tint: 'pink', header: 'image', image: 'x', position: 20, emoji: '🎉' })
})
