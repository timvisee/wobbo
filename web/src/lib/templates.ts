// Templates of projects and tasks. Dates in them count from a day, such as the
// day you leave for a packing list, which is picked when using the template.

import { DAY_CODES, addDays, daysBetween, daysInMonth, nthWeekday, format, weekday } from './dates'
import { relink } from './references'
import { withoutImage, type Look } from './looks'
import type { Task } from './types'

/** What is copied from a task as is. Leaving something out means the default. */
const FIELDS = ['description', 'priority', 'labels', 'due_time', 'recurrence', 'assignee_id', 'turns'] as const

export type TemplateTask = { content: string } & Partial<Pick<Task, (typeof FIELDS)[number]>> & {
  /** When it is due, in days from the day. */
  day?: number
  /** Until when it is hidden, in days from the day. */
  wait?: number
  /** Position in the list of the task that it waits for. */
  after?: number
  /** What its ID was, if others have a link to it. */
  was?: string
  /** Position in the list of sections. */
  section?: number
  /** Position in the list of tasks, always an earlier one. */
  parent?: number
}

/** Stored as JSON. New versions of the app can add fields, so ignore unknown ones. */
export interface TemplateData {
  version: 1
  kind: 'project' | 'task'
  color: string
  layout: 'list' | 'board'
  /** Without a picture. */
  look?: Look
  sections: string[]
  tasks: TemplateTask[]
}

interface Source extends Pick<TemplateData, 'kind' | 'color' | 'layout'> {
  look?: Look | null
  sections: { id: string; name: string }[]
  tasks: Task[]
}

const isDefault = (value: unknown) => value == null || value === '' || (Array.isArray(value) && !value.length)

/** What tasks got from a template that is being changed, by ID. */
export type Given = Record<string, Pick<TemplateTask, 'day' | 'assignee_id' | 'turns'> & { due_date: string | null }>

/** Make a template, with dates relative to a day. Changing one keeps what was `given`, unless that changed. */
export function snapshot({ kind, color, layout, look, sections, tasks }: Source, day: string, given: Given = {}): TemplateData {
  const included = new Set(tasks.map(({ id }) => id))
  const parentOf = ({ parent_id }: Task) => (parent_id && included.has(parent_id) ? parent_id : null)
  const children = Map.groupBy([...tasks].sort((a, b) => a.position - b.position), parentOf)
  const result: TemplateTask[] = []
  const indexes = new Map<string, number>()
  const add = (task: Task, parent?: number) => {
    const item: TemplateTask = { content: task.content }
    for (const field of FIELDS) {
      const value = task[field]
      if (!isDefault(value) && !(field === 'priority' && value === 4)) Object.assign(item, { [field]: value })
    }
    if (task.due_date) item.day = daysBetween(day, task.due_date)
    const from = given[task.id]
    // A repeating task got the first day that fits, which isn't the one in the template.
    if (from && item.day !== undefined && from.day !== undefined && from.due_date === task.due_date) item.day = from.day
    // Others have no access to the project that is only there to change it.
    if (from?.assignee_id && !item.assignee_id) item.assignee_id = from.assignee_id
    if (from?.turns?.length && !item.turns && item.recurrence) item.turns = from.turns
    if (task.wait_until) item.wait = daysBetween(day, task.wait_until)
    const section = sections.findIndex(({ id }) => id === task.section_id)
    if (parent !== undefined) item.parent = parent
    else if (section >= 0) item.section = section
    const index = result.push(item) - 1
    indexes.set(task.id, index)
    for (const child of children.get(task.id) ?? []) add(child, index)
  }
  for (const task of children.get(null) ?? []) add(task)
  for (const { id, waits_for } of tasks) {
    const after = indexes.get(waits_for ?? '')
    if (after !== undefined) result[indexes.get(id)!].after = after
  }
  const texts = result.map(({ content, description = '' }) => `${content}\n${description}`).filter((text) => text.includes('?task='))
  if (texts.length) for (const [id, index] of indexes) if (texts.some((text) => text.includes(`?task=${id}`))) result[index].was = id
  const plain = kind === 'project' ? withoutImage(look) : undefined
  return { version: 1, kind, color, layout, ...(plain && { look: plain }), sections: sections.map(({ name }) => name), tasks: result }
}

/** The day that dates most likely count from: that of the task, or the last one. */
export function suggestDay(tasks: Task[], kind: TemplateData['kind']): string | null {
  const dated = tasks.filter((task) => task.due_date)
  if (!dated.length) return null
  const ids = new Set(tasks.map(({ id }) => id))
  const top = kind === 'task' ? tasks.find(({ parent_id }) => !parent_id || !ids.has(parent_id)) : undefined
  if (top?.due_date) return top.due_date
  const once = dated.filter((task) => !task.recurrence).map((task) => task.due_date!).sort()
  return once.at(-1) ?? dated.map((task) => task.due_date!).sort()[0]
}

export const hasDates = ({ tasks }: TemplateData) => tasks.some(({ day, wait }) => day !== undefined || wait !== undefined)

/** The first day to use a template for without anything being due already. */
export const firstDay = ({ tasks }: TemplateData, today: string) =>
  addDays(today, Math.max(0, ...tasks.map(({ day }) => -(day ?? 0))))

/** The first day on or after a date that fits how a task repeats. */
export function fit(rule: string | null | undefined, date: string): string {
  const parts = Object.fromEntries((rule ?? '').split(';').map((part) => part.split('='))) as Record<string, string>
  const month = Number(parts.BYMONTHDAY)
  const fits = (date: string) => {
    if (/\d/.test(parts.BYDAY ?? '')) return date === nthWeekday(date, parseInt(parts.BYDAY), DAY_CODES.indexOf(parts.BYDAY.slice(-2)))
    if (parts.BYDAY) return parts.BYDAY.split(',').includes(DAY_CODES[weekday(date)])
    if (month && parts.FREQ === 'MONTHLY') return Number(date.slice(8)) === (month < 0 ? daysInMonth(date) : Math.min(month, daysInMonth(date)))
    return true
  }
  for (let i = 0; i < 36; i++) if (fits(addDays(date, i))) return addDays(date, i)
  return date
}

export const dateOf = ({ day, recurrence }: TemplateTask, on: string) => (day === undefined ? null : fit(recurrence, addDays(on, day)))

interface Target {
  project_id: string
  /** IDs for the sections of the template. */
  sections: string[]
  /** Who tasks can be assigned to. */
  people: string[]
}

/** The tasks to add for a template, parents first. */
export function expand({ tasks }: TemplateData, on: string, { project_id, sections, people }: Target, newId: () => string) {
  const ids = tasks.map(newId)
  const became = new Map(tasks.flatMap(({ was }, i) => (was ? [[was, ids[i]] as const] : [])))
  return tasks.map((item, i) => {
    const fields = Object.fromEntries(FIELDS.filter((field) => item[field] !== undefined).map((field) => [field, item[field]])) as Partial<Task>
    if (!people.includes(fields.assignee_id ?? '')) delete fields.assignee_id
    if (!fields.turns?.every((id) => people.includes(id))) delete fields.turns
    return {
      ...fields,
      id: ids[i],
      content: relink(item.content, became),
      ...(item.description && { description: relink(item.description, became) }),
      project_id,
      ...(item.parent !== undefined ? { parent_id: ids[item.parent] } : { section_id: sections[item.section ?? -1] ?? null }),
      due_date: dateOf(item, on),
      ...(item.wait !== undefined && { wait_until: addDays(on, item.wait) }),
      ...(item.after !== undefined && { waits_for: ids[item.after] }),
    }
  })
}

/** Such as "3 days before". */
export function describeDay(days: number): string {
  if (!days) return 'on the day'
  const n = Math.abs(days)
  const [count, unit] = n % 7 === 0 ? [n / 7, 'week'] : [n, 'day']
  return `${count} ${unit}${count === 1 ? '' : 's'} ${days < 0 ? 'before' : 'after'}`
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

export function describe({ kind, sections, tasks }: TemplateData): string {
  if (kind === 'task') return tasks.length > 1 ? `A task with ${plural(tasks.length - 1, 'subtask')}` : 'A task'
  return [plural(tasks.length, 'task'), ...(sections.length ? [plural(sections.length, 'section')] : [])].join(', ')
}

export const longDate = (date: string) => format(date, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })

// Examples, to get an idea of what templates are for. Each line is a task, with
// when it is due and how it repeats.

function example(name: string, color: string, sections: Record<string, string[]>): { name: string; data: TemplateData } {
  const names = Object.keys(sections)
  const tasks = names.flatMap((title, section) => sections[title].map((line): TemplateTask => {
    const [content, day, recurrence] = line.split('|')
    return { content, section, ...(day && { day: Number(day) }), ...(recurrence && { recurrence }) }
  }))
  return { name, data: { version: 1, kind: 'project', color, layout: 'list', sections: names, tasks } }
}

export const EXAMPLES = [
  example('Packing list', 'blue', {
    'Before leaving': ['Check passports and tickets|-14', 'Ask someone to water the plants|-7', 'Do the laundry|-2', 'Empty the fridge|-1', 'Take out the trash|0'],
    Clothes: ['Underwear and socks', 'Shirts', 'Something warm', 'Rain jacket', 'Swimwear'],
    Toiletries: ['Toothbrush and toothpaste', 'Medicine', 'Sunscreen'],
    'Hand luggage': ['Passport', 'Wallet', 'Chargers', 'Headphones', 'Something to read'],
  }),
  example('Moving house', 'orange', {
    'Weeks before': ['Book movers or a van|-42', 'Collect boxes|-35', 'Arrange internet for the new place|-28', 'Pack what you rarely use|-21', 'Pass on the new address|-14'],
    'Last week': ['Pack the kitchen|-3', 'Defrost the freezer|-2', 'Pack a bag for the first night|-1'],
    'Moving day': ['Read the meters|0', 'Hand over the keys|0'],
    After: ['Set up the beds|0', 'Change the address on documents|7', 'Recycle the boxes|14'],
  }),
  example('Weekly cleaning', 'teal', {
    'Every week': ['Vacuum the floors|0|FREQ=WEEKLY', 'Clean the bathroom|0|FREQ=WEEKLY', 'Clean the kitchen|1|FREQ=WEEKLY', 'Change the towels|1|FREQ=WEEKLY'],
    'Now and then': ['Change the bed sheets|0|FREQ=WEEKLY;INTERVAL=2;FLEX=1', 'Clean the fridge|7|FREQ=MONTHLY;FLEX=1', 'Wash the windows|14|FREQ=MONTHLY;INTERVAL=3;FLEX=1'],
  }),
]
