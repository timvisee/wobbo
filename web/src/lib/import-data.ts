// The complete data of another app, as JSON. Either as a file with everything,
// such as from its API, or as a ZIP file with a file for each kind of thing.
// Unlike backups with CSV files, these have completed tasks.
//
// These come from different tools and versions, so all fields can be missing.

import { MAX_LEVELS } from './types'
import {
  atMoment, cut, fingerprint, newProject, newTask, openParents, quote, readSchedule,
  type Context, type ImportProject, type ImportTask,
} from './importing'

type Item = Record<string, unknown>
/** Lists of things by what they are. */
export type Lists = Partial<Record<keyof typeof KINDS, Item[]>>

/** Names that files and lists have. */
const KINDS = {
  tasks: ['items', 'tasks', 'completed', 'completed_items', 'completed_tasks', 'tasks_completed', 'items_archive'],
  projects: ['projects', 'archived_projects', 'projects_archived'],
  sections: ['sections', 'archived_sections', 'sections_archived'],
  comments: ['notes', 'comments', 'item_notes'],
  labels: ['labels'],
  people: ['collaborators'],
}

const isItem = (value: unknown): value is Item => typeof value === 'object' && value !== null && !Array.isArray(value)
const toList = (value: unknown): Item[] | undefined => {
  if (Array.isArray(value)) return value.filter(isItem)
  // A page of a longer list.
  if (isItem(value)) return toList(['items', 'results', 'tasks'].map((name) => value[name]).find(Array.isArray))
}

/** Add what is in a file to the lists. Returns whether there was anything. */
export function collect(lists: Lists, name: string, content: unknown): boolean {
  const add = (name: string, value: unknown) => {
    const kind = (Object.keys(KINDS) as (keyof typeof KINDS)[]).find((kind) => KINDS[kind].includes(name.toLowerCase().replace(/[\s-]+/g, '_')))
    const found = kind && toList(value)
    if (!found) return false
    const list = (lists[kind] ??= [])
    for (const item of found) list.push(name.includes('completed') ? { ...item, checked: true } : item)
    return true
  }
  if (add(name, content)) return true
  if (!isItem(content)) return false
  return Object.entries(content).map(([name, value]) => add(name, value)).some(Boolean)
}

const text = (value: unknown) => (typeof value === 'string' || typeof value === 'number' ? String(value).trim() : '')
/** The first of these fields that has something. */
const first = (item: Item, ...names: string[]) => names.map((name) => text(item[name])).find(Boolean) ?? ''
const isSet = (item: Item, ...names: string[]) => names.some((name) => item[name] === true || item[name] === 1)
const moment = (item: Item, ...names: string[]) => Date.parse(first(item, ...names)) || undefined
const order = (item: Item) => Number(first(item, 'child_order', 'order', 'section_order', 'item_order')) || 0

const COLORS: [RegExp, string][] = [
  [/red/, 'red'], [/orange/, 'orange'], [/yellow/, 'yellow'], [/olive|lime|green/, 'green'], [/mint|teal|turquoise/, 'teal'],
  [/blue/, 'blue'], [/grape|violet|lavender|purple/, 'purple'], [/magenta|salmon|pink/, 'pink'],
]

const readColor = (item: Item) => COLORS.find(([pattern]) => pattern.test(first(item, 'color')))?.[1] ?? 'gray'

export const readLabels = ({ labels = [] }: Lists) =>
  labels.filter((label) => first(label, 'name') && !isSet(label, 'is_deleted')).map((label) => ({ name: cut(first(label, 'name').replace(/\s+/g, '-'), 60), color: readColor(label), favorite: isSet(label, 'is_favorite') }))

const isDone = (item: Item) => isSet(item, 'checked', 'is_completed') || !!first(item, 'completed_at', 'date_completed')
const doneAt = (item: Item) => moment(item, 'completed_at', 'date_completed', 'completed_date')

/** Read everything in the lists. `me` is the ID of the user there. */
export function readLists(lists: Lists, context: Context, me?: string): ImportProject[] {
  const projects = new Map<string, { project: ImportProject; sections: Map<string, number> }>()
  const place = (id: string) => {
    const known = projects.get(id)
    if (known) return known
    const source = lists.projects?.find((project) => first(project, 'id') === id)
    const project = newProject(context, source ? first(source, 'name') : 'Imported', `csv:${id || fingerprint(JSON.stringify(lists.tasks))}`)
    if (source) {
      project.inbox ||= isSet(source, 'inbox_project', 'is_inbox_project')
      project.archived = isSet(source, 'is_archived') && !project.inbox
      project.favorite = isSet(source, 'is_favorite')
      if (first(source, 'view_style') === 'board') project.layout = 'board'
      project.color = readColor(source)
    }
    const sections = new Map<string, number>()
    for (const section of (lists.sections ?? []).filter((section) => first(section, 'project_id') === id && !isSet(section, 'is_deleted')).sort((a, b) => order(a) - order(b))) {
      const name = cut(first(section, 'name'), 120)
      if (!name) continue
      const index = project.sections.push(name) - 1
      sections.set(first(section, 'id'), index)
      if (isSet(section, 'is_archived')) (project.archived_sections ??= []).push(index)
    }
    const found = { project, sections }
    projects.set(id, found)
    return found
  }
  for (const project of [...(lists.projects ?? [])].sort((a, b) => order(a) - order(b))) if (!isSet(project, 'is_deleted')) place(first(project, 'id'))
  const deleted = new Set((lists.projects ?? []).filter((project) => isSet(project, 'is_deleted')).map((project) => first(project, 'id')))

  // A task can be there more than once: every time that a repeating one was
  // completed. It is only done when it isn't in the list of open tasks.
  const tasks = new Map<string, Item>()
  const times = new Map<string, number[]>()
  for (const [index, item] of (lists.tasks ?? []).entries()) {
    if (isSet(item, 'is_deleted') || !first(item, 'content') || deleted.has(first(item, 'project_id'))) continue
    const id = first(item, 'task_id', 'id') || `#${index}`
    const known = tasks.get(id)
    const at = isDone(item) && doneAt(item)
    if (at) times.set(id, [...(times.get(id) ?? []), at])
    const isLater = known && isDone(known) && (!isDone(item) || (doneAt(item) ?? 0) > (doneAt(known) ?? 0))
    if (!known || isLater) tasks.set(id, item)
  }
  const notes = Map.groupBy((lists.comments ?? []).filter((note) => !isSet(note, 'is_deleted') && first(note, 'content')), (note) => first(note, 'item_id', 'task_id'))
  const people = new Map((lists.people ?? []).map((person) => [first(person, 'id'), first(person, 'full_name', 'name')]))
  const labelNames = new Map((lists.labels ?? []).map((label) => [first(label, 'id'), first(label, 'name')]))

  const parentOf = (item: Item) => {
    const parent = tasks.get(first(item, 'parent_id'))
    return parent && first(parent, 'project_id') === first(item, 'project_id') ? first(item, 'parent_id') : ''
  }
  const below = Map.groupBy([...tasks].sort(([, a], [, b]) => order(a) - order(b)), ([, item]) => parentOf(item))
  const add = ([id, item]: [string, Item], path: number[]) => {
    const { project, sections } = place(first(item, 'project_id'))
    const task = readTask(id, item, project, labelNames, context)
    const done = [...new Set(times.get(id))]
    if (done.length && (task.completed_at === undefined || done.length > 1)) task.done = done.map((at) => ({ at }))
    const who = first(item, 'responsible_uid', 'assignee_id')
    if (who && who === me) task.mine = true
    else if (people.get(who)) task.task.description = [task.task.description, `Assigned to: ${people.get(who)}`].filter(Boolean).join('\n\n')
    for (const note of notes.get(id) ?? []) task.comments.push({ content: cut(first(note, 'content'), 20_000), at: moment(note, 'posted_at', 'posted') })
    if (path.length) task.parent = path.at(-1)
    else task.section = sections.get(first(item, 'section_id'))
    const own = [...path, project.tasks.push(task) - 1].slice(0, MAX_LEVELS - 1)
    below.get(id)?.forEach((child) => add(child, own))
    // Not twice, when tasks are part of each other.
    below.delete(id)
  }
  below.get('')?.forEach((task) => add(task, []))
  for (const { project } of projects.values()) openParents(project.tasks)
  return [...projects.values()].map(({ project }) => project)
}

function readTask(id: string, item: Item, project: ImportProject, labelNames: Map<string, string>, { today }: Context): ImportTask {
  const content = first(item, 'content').replace(/^\* /, '')
  const due = isItem(item.due) ? item.due : {}
  const written = first(due, 'date', 'datetime')
  const notes = [first(item, 'description')]
  const problem = (what: string, about: string) => {
    project.problems.push(`${quote(content)}: ${what} wasn’t understood, so it’s in the description`)
    notes.push(about)
  }
  // With seconds, and sometimes an exact moment.
  const exact = /(Z|[+-]\d\d:?\d\d)$/.test(written) ? new Date(written) : undefined
  let schedule = exact && !Number.isNaN(exact.getTime()) ? atMoment(exact) : readSchedule(written, '', today)
  if (!schedule) problem(`the date “${written}”`, `Date: ${written}`)
  if (isSet(due, 'is_recurring', 'recurring')) {
    const repeat = first(due, 'string')
    const recurrence = readSchedule(repeat, first(due, 'lang'), schedule?.due_date ?? today)?.recurrence
    if (recurrence) schedule = { due_date: today, ...schedule, recurrence }
    else problem(`the repeat “${repeat}”`, `Repeats: ${repeat}`)
  }
  const deadline = isItem(item.deadline) ? first(item.deadline, 'date') : ''
  if (deadline) notes.push(`Deadline: ${deadline}`)
  // Here 4 is the most urgent, although people see it as 1.
  const priority = 5 - (Number(item.priority) || 1)
  const labels = (Array.isArray(item.labels) ? item.labels : []).map((label) => labelNames.get(text(label)) ?? text(label))
  const task = newTask(content, notes, { ...schedule, priority: [1, 2, 3, 4].includes(priority) ? priority : 4, labels, at: moment(item, 'added_at', 'created_at', 'date_added') })
  if (!id.startsWith('#')) task.source = id
  if (isDone(item)) {
    const at = doneAt(item)
    task.completed_at = at ?? Date.now()
    // Without a date it would count for today.
    if (!at) task.done = []
  }
  return task
}
