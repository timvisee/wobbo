// Predicts the next occurrence of a recurring task, so that completing one works
// offline. Has to match src/recurrence.rs, both are tested with the same cases.

import { DAY_CODES, addDays, addMonths, daysBetween, daysInMonth, nthWeekday, weekday } from './dates'

/** Dates are compared as text, so there is none after the year 9999. */
export function nextOccurrence(rule: string, due: string, today: string): string | null {
  const next = findNext(rule, due, today)
  const end = endOf(rule)
  if (next && end && next > end) return null
  // Years with more digits start with a plus.
  return next?.startsWith('+') ? null : next
}

/** The last day that it can be due. */
export function endOf(rule: string): string | null {
  const [, year, month, day] = /(?:^|;)UNTIL=(\d{4})(\d\d)(\d\d)/.exec(rule) ?? []
  return year ? `${year}-${month}-${day}` : null
}
export const withEnd = (rule: string, end: string | null) => rule.replace(/;UNTIL=\d+/, '') + (end ? `;UNTIL=${end.replaceAll('-', '')}` : '')

/**
 * The rule to go on with. It remembers the day when the next month is too short
 * for it, as it would stay on that earlier day otherwise.
 */
export function ruleAfter(rule: string, due: string, next: string): string {
  const fixed = /FREQ=(MONTHLY|YEARLY)/.test(rule) && !/BYMONTHDAY|BYDAY|FROM=DONE|FLEX/.test(rule)
  return fixed && next.slice(8) < due.slice(8) ? `${rule};BYMONTHDAY=${Number(due.slice(8))}` : rule
}

function findNext(rule: string, due: string, today: string): string | null {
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
      if (date.startsWith('+')) return null
      const week = Math.floor(daysBetween(monday, date) / 7)
      if (days.includes(weekday(date)) && week % interval === 0) return date
    }
    return null
  }

  const step = interval * (parts.FREQ === 'YEARLY' ? 12 : 1)
  const day = Number(parts.BYMONTHDAY ?? base.slice(8))
  // Such as the first monday, 1MO.
  const on = parts.BYDAY && { nth: parseInt(parts.BYDAY), day: DAY_CODES.indexOf(parts.BYDAY.slice(-2)) }
  for (let month = `${base.slice(0, 8)}01`; ; month = addMonths(month, step)) {
    const last = daysInMonth(month)
    if (month.startsWith('+')) return null
    const date = on ? nthWeekday(month, on.nth, on.day) : `${month.slice(0, 8)}${String(day === -1 ? last : Math.min(day, last)).padStart(2, '0')}`
    if (date > after) return date
  }
}
