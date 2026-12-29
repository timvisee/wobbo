import { expect, test } from 'vitest'
import { levelOf, thresholds, weeksUntil } from './heatmap'

test('one busy day leaves room for the others', () => {
  const steps = thresholds([0, 1, 1, 2, 3, 4, 5, 6, 1000])
  expect(steps).toEqual([1, 2, 4, 6])
  expect([0, 1, 2, 5, 1000].map((count) => levelOf(count, steps))).toEqual([0, 1, 2, 3, 4])
  expect(thresholds([])).toEqual([1, 2, 3, 4])
  expect(thresholds([1, 1, 1])).toEqual([1, 2, 3, 4])
})

test('weeks end today', () => {
  const weeks = weeksUntil('2026-12-29', 0)
  expect(weeks.length).toBe(53)
  expect(weeks[52].days).toEqual(['2026-12-28', '2026-12-29', null, null, null, null, null])
  expect(weeks[0].days[0]).toBe('2025-12-29')
  expect(weeks.filter(({ month }) => month).length).toBe(12)
  expect(weeksUntil('2026-12-29', 6)[52].days[0]).toBe('2026-12-27')
})
