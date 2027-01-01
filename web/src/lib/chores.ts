// Repeating roughly every so often, and taking turns.
//
// A flexible task has a date to aim for, with some slack around it. Before that
// it's too early, so it stays out of the way. From then on it's a good time, and
// it never becomes overdue. Doing it starts over from that day.

import { daysBetween, localDate } from './dates'
import type { Member, Schedule, Task } from './types'

const LENGTH: Record<string, number> = { DAILY: 1, WEEKLY: 7, MONTHLY: 30, YEARLY: 365 }

const partsOf = (rule: string) => rule.split(';').map((part) => part.split('=') as [string, string])

export const isFlexible = ({ recurrence }: Pick<Schedule, 'recurrence'>) => !!recurrence?.split(';').includes('FLEX=1')

/** Turn a rule into one that is flexible, or not when that makes no sense. */
export function flexibleRule(rule: string): string | null {
  const parts = partsOf(rule)
  if (parts.some(([name, value]) => name === 'BYDAY' && value.includes(','))) return null
  return [...parts.filter(([name]) => name === 'FREQ' || name === 'INTERVAL').map((part) => part.join('=')), 'FLEX=1', ...parts.filter(([name]) => name === 'UNTIL').map((part) => part.join('='))].join(';')
}
export const strictRule = (rule: string) => rule.replace(';FLEX=1', '')

/** Days between two times, and how many of those it may be early or late. */
export function rhythm(rule: string): { days: number; slack: number } {
  const { FREQ, INTERVAL = '1' } = Object.fromEntries(partsOf(rule))
  const days = LENGTH[FREQ] * Number(INTERVAL)
  return { days, slack: Math.max(1, Math.round(days / 4)) }
}

export type Ripeness = {
  phase: 'early' | 'good' | 'late'
  /** How far along it is, 1 when it's as late as it should get. */
  level: number
}

/** How much it's time for a flexible task again. */
export function ripeness({ due_date, recurrence }: Schedule, today: string): Ripeness | null {
  if (!due_date || !recurrence || !isFlexible({ recurrence })) return null
  const { days, slack } = rhythm(recurrence)
  const past = daysBetween(due_date, today)
  // Never on the day it was done, for what comes back every day.
  const phase = past < -Math.min(slack, days - 1) ? 'early' : past <= slack ? 'good' : 'late'
  return { phase, level: Math.min(1, Math.max(0, (days + past) / (days + slack))) }
}

/** Whether a task had to be done before today. Flexible ones never do. */
export const isOverdue = (task: Schedule, today: string) => !!task.due_date && task.due_date < today && !isFlexible(task)
export const isGoodTime = (task: Schedule, today: string) => ['good', 'late'].includes(ripeness(task, today)?.phase ?? '')

/** Longest overdue first, compared to how often they come back. */
export const byRipeness = (today: string) => (a: Task, b: Task) => ripeness(b, today)!.level - ripeness(a, today)!.level || a.due_date!.localeCompare(b.due_date!)

/** Such as “12 days ago”. */
export function ago(date: string, today: string): string {
  const days = daysBetween(date, today)
  if (days <= 0) return 'today'
  if (days === 1) return 'yesterday'
  if (days < 21) return `${days} days ago`
  if (days < 60) return `${Math.round(days / 7)} weeks ago`
  if (days < 700) return `${Math.round(days / 30.4)} months ago`
  return `${Math.round(days / 365)} years ago`
}

/** What to know about a flexible task, in a few words. Or in even less, next to a meter. */
export function describeRipeness(task: Task, today: string, short = false): string {
  const phase = ripeness(task, today)?.phase
  const last = task.last_done_at ? `last done ${ago(localDate(task.last_done_at), today)}` : 'not done yet'
  if (phase === 'good' && !short) return `Good time, ${last}`
  if (phase === 'late') return `Been a while, ${last}`
  return last[0].toUpperCase() + last.slice(1)
}

/** Everyone who takes turns with a task, in order. Empty when it doesn't apply. */
export function turnsOf(task: Pick<Task, 'turns' | 'recurrence'>, members: Member[]): Member[] {
  if (!task.recurrence) return []
  // Data from before this existed may still be around.
  const people = (task.turns ?? []).flatMap((id) => members.find((member) => member.id === id) ?? [])
  return people.length > 1 ? people : []
}

/** Whose turn it is after the current one. Skips who can’t sign in, they keep their place. */
export function nextTurn(task: Pick<Task, 'turns' | 'recurrence' | 'assignee_id'>, members: Member[]): Member | undefined {
  const people = turnsOf(task, members)
  const from = people.findIndex(({ id }) => id === task.assignee_id) + 1
  return [...people.slice(from), ...people.slice(0, from)].find(({ disabled }) => !disabled)
}

/** How often to repeat a task that people start taking turns with. */
export const REPEATS = { day: 'every day', week: 'every week', fortnight: 'every 2 weeks', month: 'every month' }
export type Repeat = keyof typeof REPEATS

/** Make a task repeat from its date, or from today. */
export function repeating({ due_date, due_time }: Schedule, repeat: Repeat, today: string): Schedule {
  const from = due_date ?? today
  const rule = { day: 'FREQ=DAILY', week: 'FREQ=WEEKLY', fortnight: 'FREQ=WEEKLY;INTERVAL=2', month: `FREQ=MONTHLY;BYMONTHDAY=${Number(from.slice(8))}` }[repeat]
  return { due_date: from, due_time, recurrence: rule }
}
