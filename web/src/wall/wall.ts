// What goes where on a wall display. The page works out what day it is by
// itself, so that it's right without a connection too.

import { isFlexible, isGoodTime, isOverdue } from '../lib/chores'
import { addDays, daysBetween } from '../lib/dates'
import { color } from '../lib/palette'
import { PRIORITY_NAMES } from '../lib/priorities'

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
  /** For those that repeat, which go on to their next date instead. */
  last_done_at?: number | null
  /** Position in the list of projects. */
  project: number
  /** Leaves out those that the display isn't about. */
  labels: string[]
}

export const GROUPINGS = { person: 'Person', project: 'Project', label: 'Label', priority: 'Priority', none: 'One list' }
export type Grouping = keyof typeof GROUPINGS

export interface WallView {
  name: string
  theme: 'auto' | 'light' | 'dark'
  clock: 'auto' | '12' | '24'
  accent: string | null
  /** Where the screen hangs. */
  timezone: string
  /** What the columns stand for. */
  group_by: Grouping
  /** Labels to show, or everything when empty. */
  only: string[]
  people: string[]
  /** The name is missing for those without a task here. */
  projects: { name: string | null; color: string }[]
  label_colors: Record<string, string>
  tasks: WallTask[]
  /** Someone who tries out Wobbo made it. */
  demo_until?: number | null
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

export interface Group {
  key: string
  name: string
  color: string
  /** Shown in front of the name. */
  sign: string
  has: (task: WallTask) => boolean
}
export interface Column extends Group {
  overdue: WallTask[]
  today: WallTask[]
  done: WallTask[]
}

const SHADES = ['teal', 'orange', 'purple', 'blue', 'pink', 'green', 'yellow', 'brown']

/** What tasks can be divided in, in order. */
export function groups(view: WallView): Group[] {
  switch (view.group_by) {
    case 'project':
      return view.projects.map(({ name, color: shade }, i) => ({ key: `${i}`, name: name ?? '', color: color(shade), sign: '', has: (task) => task.project === i }))
    case 'label': {
      const names = [...new Set([...view.only, ...view.tasks.flatMap(({ labels }) => labels)])].sort((a, b) => a.localeCompare(b))
      return [
        ...names.map((name, i) => ({ key: `@${name}`, name, color: color(view.label_colors[name] ?? SHADES[i % SHADES.length]), sign: '@', has: (task: WallTask) => task.labels.includes(name) })),
        { key: '', name: 'No label', color: color('gray'), sign: '', has: (task) => !task.labels.length },
      ]
    }
    case 'priority':
      return [1, 2, 3, 4].map((priority) => ({ key: `${priority}`, name: priority === 4 ? 'No priority' : PRIORITY_NAMES[priority], color: `var(--p${priority})`, sign: '', has: (task) => task.priority === priority }))
    case 'none':
      return [{ key: '', name: 'Today', color: 'var(--accent)', sign: '', has: () => true }]
    default:
      return [
        ...view.people.map((name, i) => ({ key: `${i}`, name, color: color(SHADES[i % SHADES.length]), sign: ([...name][0] ?? '').toUpperCase(), has: (task: WallTask) => task.person === i })),
        { key: '', name: 'Anyone', color: color('gray'), sign: '?', has: (task) => task.person === null },
      ]
  }
}

const order = (a: WallTask, b: WallTask) =>
  a.due_date.localeCompare(b.due_date) || (a.due_time ?? '99').localeCompare(b.due_time ?? '99') || a.priority - b.priority

/** The groups that fit on the screen. Leaves out those that have nothing to do. */
export function columns(view: WallView, today: string, most = 6): Column[] {
  const fill = (group: Group): Column => {
    const own = view.tasks.filter(group.has).sort(order)
    const open = own.filter((task) => task.completed_at === null)
    return {
      ...group,
      overdue: open.filter((task) => isOverdue(task, today)),
      today: [
        ...open.filter((task) => task.due_date === today && !isFlexible(task)),
        // Whenever it suits, so these go last.
        ...open.filter((task) => isGoodTime(task, today)),
      ],
      done: own.filter((task) => task.completed_at !== null && momentIn(view.timezone, task.completed_at).date === today),
    }
  }
  const busy = (column: Column) => column.overdue.length + column.today.length + column.done.length > 0
  const all = groups(view).map(fill)
  // A few people always have their place.
  const fixed = view.group_by === 'person' && view.people.length <= 4
  const shown = all.filter((column) => busy(column) || (fixed && column.key !== ''))
  if (!shown.length) return [fill({ key: '', name: 'Today', color: 'var(--accent)', sign: '', has: () => false })]
  if (shown.length <= most) return shown
  const first = shown.slice(0, most - 1)
  const rest = shown.slice(most - 1)
  return [...first, fill({ key: 'rest', name: 'Other', color: color('gray'), sign: '', has: (task) => rest.some((group) => group.has(task)) && !first.some((group) => group.has(task)) })]
}

/** Shares of the screen, so that who has a lot gets more of the width. */
export const width = ({ overdue, today, done }: Column) => Math.min(0.85 + 0.12 * (overdue.length + today.length) + 0.04 * done.length, 1.45)

/** The time, with what comes after it in some countries. */
export function splitTime(time: string): [string, string] {
  const match = time.match(/^([\d:.]+)\s*(\D+)$/)
  return match ? [match[1], match[2]] : [time, '']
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
