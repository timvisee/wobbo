// What all kinds of files to import have in common, see `import.ts`.

import { addMonths, daysBetween, makeDate } from './dates'
import type { Look } from './looks'
import { parse } from './quickadd'
import { withEnd } from './recurrence'
import { MAX_LEVELS, type Schedule } from './types'
import type { View } from './views'

export interface ImportTask {
  /** Its ID in the file, to recognize it when that is imported again. */
  source?: string
  task: Partial<Schedule> & { content: string; description?: string; priority?: number; labels?: string[]; at?: number; wait_until?: string | null }
  /** Position in the list of sections. */
  section?: number
  /** Position in the list of tasks. */
  parent?: number
  /** Position in the list of tasks. */
  waits_for?: number
  /** The ID in the file of one in another project. */
  waits_outside?: string
  completed_at?: number
  /** Every time that the user completed it. Left out to count a completed task once. */
  done?: { at: number; due_date?: string | null }[]
  /** Assigned to the user. */
  mine?: boolean
  guest_name?: string
  comments: { content: string; at?: number }[]
}

export interface ImportProject {
  id: string
  /** Tells what it is, to notice when the same is imported again. */
  key: string
  inbox: boolean
  name: string
  color: string
  layout: 'list' | 'board'
  look?: Look
  /** The picture of the look, as base64. */
  image?: string
  archived: boolean
  favorite?: boolean
  view?: Partial<View>
  sections: string[]
  /** Positions of those that are archived. */
  archived_sections?: number[]
  tasks: ImportTask[]
  /** What wasn't understood, or isn't possible here. For the user to read. */
  problems: string[]
}

/** What readers need to know. */
export interface Context {
  today: string
  newId: () => string
}

export class ImportError extends Error {}

/** Cut a name that is too long, which may not end halfway a character. */
export const cut = (text: string, length: number) => [...text.slice(0, length * 2)].slice(0, length).join('').trim()

/** Short enough to mention. */
export const quote = (text: string) => `“${text.length > 60 ? `${cut(text, 57)}…` : text}”`

/** Tells whether two texts are the same, for all practical purposes. `crypto.subtle` needs HTTPS. */
export function fingerprint(text: string): string {
  let [a, b] = [0xdeadbeef, 0x41c6ce57]
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i)
    a = Math.imul(a ^ code, 2654435761)
    b = Math.imul(b ^ code, 1597334677)
  }
  return `${(a >>> 0).toString(16)}-${(b >>> 0).toString(16)}-${text.length}`
}

/** The name of a file, without folders, extension, and the number of another download. */
export const baseName = (path: string) => path.split(/[/\\]/).at(-1)!.replace(/\.\w+$/, '').replace(/(\S) ?\(\d+\)$/, '$1')

export function newProject({ newId }: Context, name: string, key: string): ImportProject {
  name = cut(name.replace(/\s+/g, ' '), 120) || 'Imported'
  return { id: newId(), key, inbox: /^inbox$/i.test(name), name, color: 'gray', layout: 'list', archived: false, sections: [], tasks: [], problems: [] }
}

/** Turn something into the name of a label, which has no spaces. */
export const cleanLabel = (label: string) => cut(label.trim().replace(/^@+/, '').trim().replace(/\s+/g, '-'), 60)

/** Make a task that fits. `notes` become the description. */
export function newTask(content: string, notes: string[], fields: Omit<ImportTask['task'], 'content' | 'description'>): ImportTask {
  let title = content.replace(/\s+/g, ' ').trim()
  if ([...title].length > 2000) {
    notes = [title, ...notes]
    title = cut(title, 2000)
  }
  const labels = new Set((fields.labels ?? []).map(cleanLabel).filter(Boolean))
  return {
    task: { ...fields, content: title, description: cut(notes.map((note) => note.trim()).filter(Boolean).join('\n\n'), 20_000), labels: [...labels].slice(0, 100) },
    comments: [],
  }
}

/** Take labels such as `@home` out of a name. */
export function splitLabels(content: string): { content: string; labels: string[] } {
  const labels = [...content.matchAll(/(?:^|\s)@([^\s@]+)/g)].map((match) => match[1])
  return { content: content.replace(/(^|\s)@[^\s@]+/g, ' ').replace(/\s+/g, ' ').trim() || content, labels }
}

/** Finds what a task is part of, from how far it is indented. Levels can be skipped. */
export class Nesting {
  #path: { indent: number; index: number }[] = []

  /** Returns the parent of a task. Tasks that are nested too deep join the last level. */
  add(indent: number, index: number): number | undefined {
    while (this.#path.length && this.#path.at(-1)!.indent >= indent) this.#path.pop()
    const parent = this.#path[Math.min(this.#path.length, MAX_LEVELS - 1) - 1]?.index
    this.#path.push({ indent, index })
    return parent
  }

  clear() {
    this.#path = []
  }
}

/** An open task can't be found below one that is done, so that one is open too. */
export function openParents(tasks: ImportTask[]) {
  // Parents come first.
  for (const task of tasks.toReversed()) {
    if (task.completed_at !== undefined || task.parent === undefined) continue
    const parent = tasks[task.parent]
    delete parent.completed_at
    delete parent.done
  }
}

// Dates.

/** Whether the day or month is first, in dates such as 05/01/2027. */
export type DateOrder = 'day' | 'month' | undefined

/** Find out from all dates in a file, as one of them can mean both. */
export function dateOrder(texts: string[]): DateOrder {
  const found = new Set<DateOrder>()
  for (const text of texts) {
    const [, a, b] = /^(\d{1,2})[/-](\d{1,2})[/-]\d{4}\b/.exec(text) ?? []
    if (Number(a) > 12) found.add('day')
    if (Number(b) > 12) found.add('month')
  }
  return found.size === 1 ? [...found][0] : undefined
}

function readTime(text: string): string | undefined {
  const [, hours, minutes, half] = /^(\d{1,2}):(\d\d)(?::\d\d(?:[.,]\d+)?)?\s*([ap]\.?m\.?)?$/i.exec(text) ?? []
  if (!hours) return
  let hour = Number(hours)
  if (half && (hour < 1 || hour > 12)) return
  if (half) hour = (hour % 12) + (/^p/i.test(half) ? 12 : 0)
  return hour < 24 && Number(minutes) < 60 ? `${String(hour).padStart(2, '0')}:${minutes}` : undefined
}

/** A date in numbers, with or without a time. */
function readNumbers(text: string, order: DateOrder): Partial<Schedule> | undefined {
  const [, date, rest] = /^(\d{4}[-/.]\d{1,2}[-/.]\d{1,2}|\d{8}|\d{1,2}[-/.]\d{1,2}[-/.]\d{4})(?:(?:T|,?\s+)(.+))?$/.exec(text) ?? []
  if (!date) return
  let [year, month, day] = /^\d{8}$/.test(date) ? [date.slice(0, 4), date.slice(4, 6), date.slice(6)] : date.split(/[-/.]/)
  if (day.length === 4) {
    // Dots are only used with the day first.
    if (date.includes('.')) order = 'day'
    if (!order && year !== month) return
    ;[year, month, day] = order === 'month' ? [day, year, month] : [day, month, year]
  }
  const due_date = makeDate(Number(year), Number(month), Number(day))
  const due_time = rest && readTime(rest.trim())
  return due_date && (due_time || !rest) ? { due_date, due_time: due_time || undefined } : undefined
}

/** A moment in the timezone of the user. */
export function atMoment(at: Date): { due_date: string; due_time: string } {
  const pad = (n: number, length = 2) => String(n).padStart(length, '0')
  return { due_date: `${pad(at.getFullYear(), 4)}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`, due_time: `${pad(at.getHours())}:${pad(at.getMinutes())}` }
}

/** Large files have the same few dates over and over. */
const parsed = new Map<string, ReturnType<typeof parse>>()
function parseOnce(text: string, today: string) {
  const key = `${today} ${text}`
  const known = parsed.get(key) ?? parse(text, { today })
  if (parsed.size > 5000) parsed.clear()
  parsed.set(key, known)
  return known
}

/** Understand a date, which is written out like a user would. */
export function readSchedule(text: string, language: string, today: string, order?: DateOrder): Partial<Schedule> | undefined {
  text = text.trim()
  if (!text) return {}
  // An exact moment, for tasks that are bound to a timezone.
  if (/^\d{4}-\d\d-\d\d[T ].*(?:Z|[+-]\d\d:?\d\d)$/.test(text)) {
    const at = new Date(text.replace(' ', 'T').replace(/([+-]\d\d)(\d\d)$/, '$1:$2'))
    return Number.isNaN(at.getTime()) ? undefined : atMoment(at)
  }
  const numbers = readNumbers(text, order)
  if (numbers) return numbers
  // Something like 31-31-2027 or 05/01/2027. Guessing would be wrong half of the time.
  if (/^\d+[-/.]\d+[-/.]\d+/.test(text)) return
  if (language && !/^en\b/i.test(language)) return
  const { content, due_date, due_time, recurrence } = parseOnce(text, today)
  // Rather keep the text than get half of it wrong.
  if (content || !due_date) return
  // Without a year it may as well be a date that has just passed.
  const passed = !recurrence && !/\d{4}/.test(text) && /^\D+ \d|^\d+\D* \D/.test(text) && daysBetween(today, due_date) > 300
  return { due_date: passed ? addMonths(due_date, -12) : due_date, due_time, recurrence }
}

/** When something happened. */
export function readMoment(text: string, today: string, order?: DateOrder): number | undefined {
  const schedule = readSchedule(text, 'en', today, order)
  if (!schedule?.due_date) return
  // In the middle of the day, for the same day in most of the world.
  return new Date(`${schedule.due_date}T${schedule.due_time ?? '12:00'}`).getTime() || undefined
}

/** Turn a rule of iCalendar (RFC 5545) into one of ours, which can do less. */
export function readRule(text: string, due: string): string | undefined {
  // Also with a time, which is of less use.
  const until = /(?:^|;)UNTIL=(\d{4})(\d\d)(\d\d)(?:T\d{6}Z?)?(?=;|$)/i.exec(text.trim())
  if (until) {
    const rule = readRule(text.trim().replace(until[0], ''), due)
    return rule && withEnd(rule, until.slice(1).join('-'))
  }
  const parts = new Map(text.trim().toUpperCase().replace(/^RRULE:/, '').split(';').filter(Boolean).map((part) => part.split('=') as [string, string]))
  let freq = parts.get('FREQ') ?? ''
  const interval = Number(parts.get('INTERVAL') ?? 1)
  const days = parts.get('BYDAY')?.split(',')
  const monthDays = parts.get('BYMONTHDAY')?.split(',').map(Number)
  const known = ['FREQ', 'INTERVAL', 'BYDAY', 'BYMONTHDAY', 'BYMONTH', 'BYSETPOS', 'WKST']
  const most: Record<string, number> = { DAILY: 36_500, WEEKLY: 5_200, MONTHLY: 1_200, YEARLY: 100 }
  if ([...parts.keys()].some((name) => !known.includes(name)) || !(interval >= 1 && interval <= most[freq]) || !Number.isInteger(interval)) return
  if (parts.has('BYMONTH') && (freq !== 'YEARLY' || Number(parts.get('BYMONTH')) !== Number(due.slice(5, 7)))) return
  // Weeks that start on another day only matter when skipping some.
  if (interval > 1 && days && (parts.get('WKST') ?? 'MO') !== 'MO') return
  let rule = ''
  if (days) {
    if (freq === 'DAILY' && interval === 1) freq = 'WEEKLY'
    const place = Number(parts.get('BYSETPOS') ?? NaN) || parseInt(days[0])
    if (freq === 'MONTHLY' && days.length === 1 && !monthDays && [1, 2, 3, 4, -1].includes(place) && /^(?:-?\d)?(?:MO|TU|WE|TH|FR|SA|SU)$/.test(days[0]) && !(parts.has('BYSETPOS') && days[0].length > 2)) {
      return `FREQ=MONTHLY${interval > 1 ? `;INTERVAL=${interval}` : ''};BYDAY=${place}${days[0].slice(-2)}`
    }
    if (freq !== 'WEEKLY' || !days.every((day) => /^(MO|TU|WE|TH|FR|SA|SU)$/.test(day)) || monthDays) return
    rule += `;BYDAY=${days.join(',')}`
  }
  if (monthDays) {
    if (freq !== 'MONTHLY' && freq !== 'YEARLY') return
    // Our own calendar link says “the last of 28 to 31”, for months that are shorter.
    const last = Math.max(...monthDays)
    const own = parts.get('BYSETPOS') === '-1' && monthDays.length === last - 27
    if (!own && (monthDays.length > 1 || parts.has('BYSETPOS'))) return
    if (!(last === -1 || (last >= 1 && last <= 31))) return
    rule += `;BYMONTHDAY=${last}`
  } else if (parts.has('BYSETPOS')) return
  return `FREQ=${freq}${interval > 1 ? `;INTERVAL=${interval}` : ''}${rule}`
}
