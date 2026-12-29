// Planning a day: which tasks to go through, how much fits, and in what order.

import { isFlexible, isGoodTime } from './chores'
import { addDays, format } from './dates'
import { countBy } from './stats'
import type { Task } from './types'

export type Reason = 'overdue' | 'today' | 'good' | 'soon' | 'important'
export interface ToPlan { task: Task; reason: Reason }

/** How many tasks to suggest, besides those that are due. */
export const SUGGESTIONS = 5
/** Suggest what is due within this many days. */
const SOON_DAYS = 3

/** Whether a task is for this person to plan. Others may count on the rest. */
export const isMine = (task: Task, me: string, owned: Set<string>) =>
  task.assignee_id ? task.assignee_id === me : owned.has(task.project_id)

/** The open tasks to go through, in order. This decides what planning is about. */
export function toPlan(tasks: readonly Task[], today: string, me: string, owned: Set<string>): ToPlan[] {
  const until = addDays(today, SOON_DAYS)
  const order: Reason[] = ['overdue', 'today', 'good', 'soon', 'important']
  const reason = (task: Task): Reason | undefined => {
    const { due_date, priority } = task
    if (isFlexible(task)) return isGoodTime(task, today) ? 'good' : undefined
    if (!due_date) return priority <= 2 ? 'important' : undefined
    if (due_date <= today) return due_date < today ? 'overdue' : 'today'
    return due_date <= until ? 'soon' : undefined
  }
  const key = ({ due_date, due_time }: Task) => `${due_date} ${due_time ?? '99'}`
  return tasks
    .filter((task) => isMine(task, me, owned))
    .flatMap((task) => { const why = reason(task); return why ? [{ task, reason: why }] : [] })
    // What repeats comes back by itself, no need to get ahead with it.
    .filter(({ task, reason }) => reason !== 'soon' || !task.recurrence)
    .sort((a, b) => order.indexOf(a.reason) - order.indexOf(b.reason)
      || key(a.task).localeCompare(key(b.task)) || a.task.priority - b.task.priority || a.task.position - b.task.position)
}

export const isSuggestion = (reason: Reason) => reason === 'good' || reason === 'soon' || reason === 'important'

/** Whether there is enough to plan to bring it up. */
export const worthPlanning = (items: ToPlan[]) =>
  items.some(({ reason }) => reason === 'overdue') || items.filter(({ reason }) => reason === 'today').length >= 3

const median = (numbers: number[]) => {
  const sorted = [...numbers].sort((a, b) => a - b)
  const half = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[half] : (sorted[half - 1] + sorted[half]) / 2
}

export interface Pace { count: number; /** Such as "on a Friday". */ when: string }

/** What someone usually completes on a day like today, given the days of all they completed. */
export function usualPace(completed: string[], today: string): Pace | null {
  const counts = countBy(completed, (day) => day)
  counts.delete(today)
  const first = [...counts.keys()].sort()[0]
  if (!first || first > addDays(today, -14)) return null
  const on = (day: string) => counts.get(day) ?? 0

  const same = Array.from({ length: 8 }, (_, i) => addDays(today, -7 * (i + 1))).filter((day) => day >= first)
  const usual = same.length >= 4 ? Math.round(median(same.map(on))) : 0
  if (usual) return { count: usual, when: `on a ${format(today, { weekday: 'long' })}` }

  const active = Array.from({ length: 28 }, (_, i) => on(addDays(today, -i - 1))).filter(Boolean)
  return active.length >= 5 ? { count: Math.round(median(active)), when: 'a day' } : null
}

/** How full the day is, in words. This is a hint, so it stays friendly. */
export function describeDay(planned: number, done: number, pace: Pace | null): { text: string; over: boolean } {
  const amount = [done && `${done} done`, planned && `${planned} planned`].filter(Boolean).join(', ') || 'Nothing planned yet'
  if (!pace) return { text: amount, over: false }
  if (planned + done <= pace.count) return { text: `${amount}. You usually finish about ${pace.count} ${pace.when}.`, over: false }
  if (!planned) return { text: `${amount}, more than usual.`, over: false }
  return { text: `${amount}, and you usually finish about ${pace.count} ${pace.when}. Maybe something can wait.`, over: true }
}

/**
 * Put the tasks of a day in the chosen order, with new ones at the end. Those
 * with a time always follow the clock, in the places that such tasks have.
 */
export function arrange(tasks: Task[], ids: string[]): Task[] {
  const places = new Map(ids.map((id, i) => [id, i]))
  const place = ({ id }: Task) => places.get(id) ?? ids.length
  const ordered = [...tasks].sort((a, b) => place(a) - place(b))
  const timed = ordered.filter((task) => task.due_time).sort((a, b) => a.due_time!.localeCompare(b.due_time!))
  return ordered.map((task) => (task.due_time ? timed.shift()! : task))
}
