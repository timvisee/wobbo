// What goes where on a wall display. The page works out what day it is by
// itself, so that it's right without a connection too.

import { isFlexible, isGoodTime, isOverdue } from '../lib/chores'
import { addDays, daysBetween } from '../lib/dates'

export interface WallTask {
  id: string
  content: string
  /** Position in the list of people, or null when it's up to anyone. */
  person: number | null
  priority: number
  due_date: string
  due_time: string | null
  recurrence: string | null
  completed_at: number | null
  project: string
  color: string
}

export interface WallView {
  name: string
  theme: 'auto' | 'light' | 'dark'
  clock: 'auto' | '12' | '24'
  accent: string | null
  timezone: string
  people: string[]
  tasks: WallTask[]
  version: string
}

export interface Moment {
  date: string
  hour: number
  minute: number
}

/** The date and time somewhere else. */
export function momentIn(timezone: string, at: Date | number): Moment {
  const options: Intl.DateTimeFormatOptions = { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }
  let format: Intl.DateTimeFormat
  try {
    format = new Intl.DateTimeFormat('en-US', { ...options, timeZone: timezone })
  } catch {
    // One that this browser doesn't know.
    format = new Intl.DateTimeFormat('en-US', options)
  }
  const parts = Object.fromEntries(format.formatToParts(at).map(({ type, value }) => [type, value]))
  return { date: `${parts.year}-${parts.month}-${parts.day}`, hour: Number(parts.hour), minute: Number(parts.minute) }
}

export interface Column {
  /** Null for anyone. */
  person: number | null
  name: string
  overdue: WallTask[]
  today: WallTask[]
  done: WallTask[]
}

const order = (a: WallTask, b: WallTask) =>
  a.due_date.localeCompare(b.due_date) || (a.due_time ?? '99').localeCompare(b.due_time ?? '99') || a.priority - b.priority

/** Everyone who fits on the screen, starting with those who have something to do. */
export function columns(view: WallView, today: string, most = 6): Column[] {
  const people = [...view.people.map((name, person) => ({ name, person: person as number | null })), { name: 'Anyone', person: null }]
  const all = people.map(({ name, person }): Column => {
    const own = view.tasks.filter((task) => task.person === person).sort(order)
    const open = own.filter((task) => task.completed_at === null)
    return {
      person,
      name,
      overdue: open.filter((task) => isOverdue(task, today)),
      today: [
        ...open.filter((task) => task.due_date === today && !isFlexible(task)),
        // Whenever it suits, so these go last.
        ...open.filter((task) => isGoodTime(task, today)),
      ],
      done: own.filter((task) => task.completed_at !== null && momentIn(view.timezone, task.completed_at).date === today),
    }
  })
  const busy = (column: Column) => column.overdue.length + column.today.length + column.done.length > 0
  // A few people always have their place. With many, only show who has something.
  const shown = all.filter((column) => busy(column) || (column.person !== null && view.people.length <= 4))
  return (shown.length ? shown : all.slice(0, 1)).slice(0, most)
}

/** Days after today that have something. */
export function coming(view: WallView, today: string, days = 6) {
  return Array.from({ length: days }, (_, i) => addDays(today, i + 1))
    .map((date) => ({ date, tasks: view.tasks.filter((task) => task.completed_at === null && task.due_date === date && !isGoodTime(task, today)).sort(order) }))
    .filter(({ tasks }) => tasks.length)
}

export function late(date: string, today: string): string {
  const days = daysBetween(date, today)
  if (days === 1) return 'yesterday'
  if (days < 14) return `${days} days ago`
  if (days < 60) return `${Math.floor(days / 7)} weeks ago`
  return 'a while ago'
}

/** Whether to use dark colors. */
export const isDark = (theme: WallView['theme'], hour: number) => (theme === 'auto' ? hour >= 20 || hour < 7 : theme === 'dark')
