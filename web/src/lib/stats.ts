// Counting completed tasks per day, week or month. Days are `YYYY-MM-DD`.

import { addDays, addMonths, weekday } from './dates'
import type { Change } from './local'

export type Unit = 'day' | 'week' | 'month'

export const startOfWeek = (date: string, weekStart: number) => addDays(date, -((weekday(date) - weekStart + 7) % 7))

export function startOf(date: string, unit: Unit, weekStart: number): string {
  if (unit === 'day') return date
  return unit === 'week' ? startOfWeek(date, weekStart) : `${date.slice(0, 8)}01`
}

/** The start of the last periods, up to the one that has today in it. */
export function periods(today: string, unit: Unit, count: number, weekStart: number): string[] {
  const last = startOf(today, unit, weekStart)
  return Array.from({ length: count }, (_, i) => {
    const back = i + 1 - count
    if (unit === 'month') return addMonths(last, back)
    return addDays(last, unit === 'week' ? back * 7 : back)
  })
}

export function countBy<T>(items: T[], key: (item: T) => string): Map<string, number> {
  const counts = new Map<string, number>()
  for (const item of items) counts.set(key(item), (counts.get(key(item)) ?? 0) + 1)
  return counts
}

/** Days in a row with something completed. Today doesn't break it yet. */
export function streak(days: Set<string>, today: string): number {
  let day = days.has(today) ? today : addDays(today, -1)
  let length = 0
  for (; days.has(day); day = addDays(day, -1)) length++
  return length
}

/** The most days in a row so far. */
export function longestStreak(days: Set<string>): number {
  let longest = 0
  for (const day of days) {
    if (days.has(addDays(day, -1))) continue
    let length = 1
    while (days.has(addDays(day, length))) length++
    longest = Math.max(longest, length)
  }
  return longest
}

/** The day of the week with the most, from 0 for Monday. Null while that says little. */
export function busiestWeekday(counts: Map<string, number>): number | null {
  const sums = Array<number>(7).fill(0)
  for (const [day, count] of counts) sums[weekday(day)] += count
  const total = sums.reduce((sum, count) => sum + count, 0)
  const most = Math.max(...sums)
  // It has to stand out from an even spread.
  if (total < 30 || most < (total / 7) * 1.2 || sums.filter((count) => count === most).length > 1) return null
  return sums.indexOf(most)
}

/** What someone completed by changes that were not sent yet. Subtasks that go along don't count, like on the server. */
export function completedBy(changes: Pick<Change, 'path' | 'body' | 'at'>[]): { id: string; at: number }[] {
  const found: { id: string; at: number }[] = []
  for (const { path, body, at } of changes) {
    const [, id, what] = /^\/tasks\/([^/?]+)\/(complete|reopen)\b/.exec(path) ?? []
    if (what === 'complete') found.push({ id, at: (body as { at?: number } | undefined)?.at ?? at ?? Date.now() })
    const last = what === 'reopen' ? found.findLastIndex((each) => each.id === id) : -1
    if (last >= 0) found.splice(last, 1)
  }
  return found
}
