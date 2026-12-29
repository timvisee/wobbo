// A year of days as a grid of weeks, colored by how much happened.
import { addDays, format } from './dates'
import { startOfWeek } from './stats'

export const LEVELS = 4

/** From which count each level starts. One very busy day doesn't make all others look empty. */
export function thresholds(counts: Iterable<number>): number[] {
  const busy = [...counts].filter((count) => count > 0).sort((a, b) => a - b)
  if (!busy.length) return [1, 2, 3, 4]
  const at = (part: number) => busy[Math.min(Math.floor(busy.length * part), busy.length - 1)]
  const steps = [1]
  for (const part of [0.25, 0.5, 0.75]) steps.push(Math.max(at(part), steps.at(-1)! + 1))
  return steps
}

export const levelOf = (count: number, steps: number[]) => steps.filter((step) => count >= step).length

export interface Week {
  days: (string | null)[]
  /** The name of the month, for the first week that starts in it. */
  month: string
}

/** The last 53 weeks, up to today. */
export function weeksUntil(today: string, weekStart: number, count = 53): Week[] {
  const first = addDays(startOfWeek(today, weekStart), -7 * (count - 1))
  let last = ''
  return Array.from({ length: count }, (_, i) => {
    const days = Array.from({ length: 7 }, (_, day) => addDays(first, i * 7 + day)).map((day) => (day <= today ? day : null))
    const month = days[0]!.slice(0, 7)
    const isNew = month !== last
    last = month
    // One at the very start may be cut off by the next.
    const fits = i > 0 || addDays(days[0]!, 14).slice(0, 7) === month
    return { days, month: isNew && fits ? format(days[0]!, { month: 'short' }) : '' }
  })
}
