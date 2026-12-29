import { expect, test } from 'vitest'
import { busiestWeekday, countBy, longestStreak, periods, startOfWeek, streak } from './stats'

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

test('the longest days in a row', () => {
  expect(longestStreak(new Set())).toBe(0)
  expect(longestStreak(new Set(['2026-01-09', '2026-01-02', '2025-12-31', '2026-01-01', '2026-01-08']))).toBe(3)
})

test('the busiest day of the week, once that says something', () => {
  // A Tuesday, and the days after it.
  const counts = (...values: number[]) => new Map(values.map((value, i) => [`2026-01-${String(6 + i).padStart(2, '0')}`, value]))
  expect(busiestWeekday(counts(12, 5, 5, 5, 5, 2, 2))).toBe(1)
  expect(busiestWeekday(counts(6, 2))).toBe(null)
  expect(busiestWeekday(counts(10, 10, 10, 9, 10, 10, 10))).toBe(null)
  expect(busiestWeekday(counts(20, 20))).toBe(null)
})
