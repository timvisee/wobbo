import { expect, test } from 'vitest'
import { isNewYear, seasonAt } from './season'

const month = (number: number, zone = 'Europe/Amsterdam') => seasonAt(new Date(2026, number - 1, 15), zone)

test('follows the months', () => {
  expect([12, 1, 2].map((number) => month(number))).toEqual(['winter', 'winter', 'winter'])
  expect([3, 5, 6, 8, 9, 11].map((number) => month(number))).toEqual(['spring', 'spring', 'summer', 'summer', 'autumn', 'autumn'])
})

test('is the other way around in the south', () => {
  expect(month(1, 'Australia/Sydney')).toBe('summer')
  expect(month(7, 'America/Argentina/Buenos_Aires')).toBe('winter')
  expect(month(4, 'Pacific/Auckland')).toBe('autumn')
})

test('knows when there are fireworks', () => {
  expect(isNewYear(new Date(2026, 11, 31, 22))).toBe(true)
  expect(isNewYear(new Date(2027, 0, 1, 1))).toBe(true)
  expect(isNewYear(new Date(2027, 0, 2))).toBe(false)
})
