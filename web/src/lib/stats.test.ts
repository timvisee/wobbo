import { expect, test } from 'vitest'
import { countBy, periods, startOfWeek, streak } from './stats'

test('weeks start on the preferred day', () => {
  // A Sunday.
  expect(startOfWeek('2026-01-04', 0)).toBe('2025-12-29')
  expect(startOfWeek('2026-01-04', 6)).toBe('2026-01-04')
  expect(startOfWeek('2026-01-03', 6)).toBe('2025-12-28')
})

test('periods', () => {
  expect(periods('2026-01-01', 'day', 2, 0)).toEqual(['2025-12-31', '2026-01-01'])
  expect(periods('2026-01-04', 'week', 2, 0)).toEqual(['2025-12-22', '2025-12-29'])
  expect(periods('2026-03-31', 'month', 3, 0)).toEqual(['2026-01-01', '2026-02-01', '2026-03-01'])
})

test('counts', () => {
  expect([...countBy(['a', 'b', 'a'], (item) => item)]).toEqual([['a', 2], ['b', 1]])
})

test('streaks', () => {
  const days = (...list: string[]) => new Set(list)
  expect(streak(days(), '2026-01-05')).toBe(0)
  expect(streak(days('2026-01-05', '2026-01-04', '2026-01-02'), '2026-01-05')).toBe(2)
  // Still going until the day is over.
  expect(streak(days('2026-01-04', '2026-01-03'), '2026-01-05')).toBe(2)
  expect(streak(days('2026-01-03'), '2026-01-05')).toBe(0)
})
