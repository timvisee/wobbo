// Predicts the next occurrence of a recurring task, so that completing one works
// offline. Has to match src/recurrence.rs, both are tested with the same cases.

import { DAY_CODES, addDays, addMonths, daysBetween, daysInMonth, weekday } from './dates'

export function nextOccurrence(rule: string, due: string, today: string): string | null {
  const parts = Object.fromEntries(rule.split(';').map((part) => part.split('='))) as Record<string, string>
  const interval = Number(parts.INTERVAL ?? 1)
  if (parts.FLEX) {
    const months = { MONTHLY: 1, YEARLY: 12 }[parts.FREQ]
    const next = months ? addMonths(today, interval * months) : addDays(today, interval * (parts.FREQ === 'WEEKLY' ? 7 : 1))
    // Never the same day, which would look like the same occurrence.
    return next === due ? addDays(next, 1) : next
  }
  const base = parts.FROM === 'DONE' ? today : due
  const after = due > today ? due : today
  const behind = Math.max(0, daysBetween(base, after))

  const every = (days: number) => addDays(base, (Math.floor(behind / days) + 1) * days)
  if (parts.FREQ === 'DAILY') return every(interval)
  if (parts.FREQ === 'WEEKLY' && !parts.BYDAY) return every(interval * 7)
  if (parts.FREQ === 'WEEKLY') {
    const days = parts.BYDAY.split(',').map((code) => DAY_CODES.indexOf(code))
    const monday = addDays(base, -weekday(base))
    for (let n = 1; n <= (interval + 1) * 7; n++) {
      const date = addDays(after, n)
      const week = Math.floor(daysBetween(monday, date) / 7)
      if (days.includes(weekday(date)) && week % interval === 0) return date
    }
    return null
  }

  const step = interval * (parts.FREQ === 'YEARLY' ? 12 : 1)
  const day = Number(parts.BYMONTHDAY ?? base.slice(8))
  for (let month = `${base.slice(0, 8)}01`; ; month = addMonths(month, step)) {
    const last = daysInMonth(month)
    const date = `${month.slice(0, 8)}${String(day === -1 ? last : Math.min(day, last)).padStart(2, '0')}`
    if (date > after) return date
  }
}
