// Reads files exported by this app and others, to import them:
//
// - JSON, our own export, or data of another app, see `import-data.ts`.
// - CSV files with a project each, as in the backups of another app. Rows are tasks,
//   sections, and notes on the task above. Subtasks follow their parent, with a
//   higher indent.
// - Any other CSV file, when its header has names that are common for tasks.
// - Checklists and calendars, see `import-text.ts` and `import-ics.ts`.
// - ZIP files with any of these, apart from plain text.

import { readCalendar } from './import-ics'
import { collect, readLists, type Lists } from './import-data'
import { googleLists, readGoogle } from './import-google'
import { readChecklist } from './import-text'
import {
  ImportError, Nesting, baseName, cut, dateOrder, fingerprint, newProject, newTask, openParents, quote, readMoment, readRule, readSchedule, splitLabels,
  type Context, type ImportProject, type ImportTask,
} from './importing'
import { withoutImage } from './looks'
import type { Settings } from './settings.svelte'
import { MAX_LEVELS, type Data, type Label, type Task, type Template } from './types'

export { ImportError, readSchedule, type ImportProject }

/** Everything in a file. Only our own export has more than projects. */
export interface Import {
  projects: ImportProject[]
  labels: Label[]
  templates: Pick<Template, 'name' | 'data'>[]
  settings: Partial<Settings>
  /** What couldn't be read at all. */
  problems: string[]
}

const only = (...projects: ImportProject[]): Import => ({ projects, labels: [], templates: [], settings: {}, problems: [] })

/** Read a file, which can have any number of projects. */
export async function readImport(name: string, bytes: Uint8Array<ArrayBuffer>, today: string, newId: () => string): Promise<Import> {
  const context = { today, newId }
  if (/\.zip$/i.test(name)) {
    const found = only()
    const lists: Lists = {}
    for (const [path, content] of await readZip(bytes)) {
      // Some systems add files of their own.
      if (!/\.(csv|tsv|json|ics|ical|md|markdown)$/i.test(path) || /(^|\/)(__MACOSX\/|\.)/.test(path)) continue
      try {
        if (/\.json$/i.test(path)) {
          const data = readJson(decode(content))
          if (!googleLists(data) && collect(lists, baseName(path), data)) continue
        }
        const { projects, labels, templates, settings } = readFile(path, content, context)
        found.projects.push(...projects)
        found.labels.push(...labels)
        found.templates.push(...templates)
        Object.assign(found.settings, settings)
      } catch (error) {
        if (!(error instanceof ImportError)) throw error
        found.problems.push(error.message)
      }
    }
    if (lists.tasks || lists.projects) found.projects.push(...readLists(lists, context))
    if (!found.projects.length) throw new ImportError(found.problems[0] ?? 'There are no files with tasks in this ZIP file')
    return found
  }
  return readFile(name, bytes, context)
}

function readFile(name: string, bytes: Uint8Array, context: Context): Import {
  const text = decode(bytes)
  if (/\.json$/i.test(name)) {
    const data = readJson(text)
    if (isExport(data)) return readExport(data, context.newId)
    const google = googleLists(data)
    if (google) return only(...readGoogle(google, context))
    const lists: Lists = {}
    if (!collect(lists, baseName(name), data) || !(lists.tasks || lists.projects)) throw new ImportError(`${quote(fileName(name))} isn’t an export with tasks`)
    return only(...readLists(lists, context))
  }
  if (/\.(ics|ical|ifb)$/i.test(name) || /^\s*BEGIN:VCALENDAR/i.test(text)) return only(...readCalendar(name, text, context))
  if (/\.(txt|text|md|markdown)$/i.test(name)) return only(readChecklist(name, text, context))
  return only(...readTable(name, text, context))
}

/** Turn a file into text. Spreadsheets on Windows use other encodings. */
export function decode(bytes: Uint8Array): string {
  const [a, b] = bytes
  if (a === 0xff && b === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (a === 0xfe && b === 0xff) return new TextDecoder('utf-16be').decode(bytes)
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return new TextDecoder('windows-1252').decode(bytes)
  }
}

// CSV files.

/** What cells are separated with: what the first line has most of, outside of quotes. */
function findSeparator(text: string): string {
  const line = /^(?:"(?:[^"]|"")*"|[^"\r\n])*/.exec(text.slice(0, 10_000).trimStart())![0].replace(/"(?:[^"]|"")*"/g, '')
  const count = (separator: string) => line.split(separator).length
  return [',', ';', '\t', '|'].reduce((best, next) => (count(next) > count(best) ? next : best))
}

/** Split into rows and cells, see RFC 4180. Quoted cells can contain anything. */
export function readCsv(text: string): string[][] {
  text = text.replace(/^\uFEFF/, '')
  // Spreadsheets can say what they separate with.
  const [hint, chosen] = /^"?sep=(.)"?\r?\n/i.exec(text) ?? []
  if (hint) text = text.slice(hint.length)
  const separator = chosen ?? findSeparator(text)
  const plain = new RegExp(`[${separator === '\t' ? '\\t' : `\\${separator}`}\\r\\n]`, 'g')
  const rows: string[][] = []
  let row: string[] = []
  let at = 0
  while (at <= text.length) {
    let cell = ''
    // Some put a space before the quote.
    const quoted = /^ *"/.exec(text.slice(at, at + 20))
    if (quoted) {
      at += quoted[0].length
      const parts = []
      for (;;) {
        const end = text.indexOf('"', at)
        parts.push(text.slice(at, end < 0 ? undefined : end))
        at = end < 0 ? text.length : end + 1
        if (end < 0 || text[at] !== '"') break
        parts.push('"')
        at++
      }
      cell = parts.join('')
    }
    plain.lastIndex = at
    const end = plain.exec(text)?.index ?? text.length
    cell += quoted ? text.slice(at, end).trimEnd() : text.slice(at, end)
    row.push(cell)
    if (text[end] !== separator || end === text.length) {
      if (row.some((value) => value.trim())) rows.push(row)
      row = []
    }
    at = end + (text.startsWith('\r\n', end) ? 2 : 1)
  }
  return rows
}

const fileName = (path: string) => path.split('/').at(-1)!

function readTable(path: string, text: string, context: Context): ImportProject[] {
  const rows = readCsv(text)
  const columns = (rows[0] ?? []).map((name) => name.trim().toUpperCase())
  if (columns.includes('TYPE') && columns.includes('CONTENT')) return [readProject(path, text, columns, rows.slice(1), context)]
  return readRows(path, text, rows, context)
}

/** Without a date it doesn't count for the statistics, as that would be for today. */
function complete(task: ImportTask, at: number | undefined) {
  task.completed_at = at ?? Date.now()
  if (!at) task.done = []
}

/** Write down who had to do something, as they may not be here. */
const assigned = (name: string) => (name ? `Assigned to: ${name.replace(/\s*\(\d+\)$/, '')}` : '')

function readProject(path: string, text: string, columns: string[], rows: string[][], context: Context): ImportProject {
  // Backups add an ID, such as `Home [2203306141].csv`. That is the same project when it has changed since.
  const [, name, id] = /^(.*?)(?:\s*\[([\w-]+)\])?$/s.exec(baseName(path))!
  const project = newProject(context, name!, `csv:${id ?? fingerprint(text)}`)
  const at = new Map(columns.map((column, index) => [column, index]))
  const read = (row: string[], column: string) => {
    const value = row[at.get(column) ?? -1]?.trim() ?? ''
    return value === 'None' && column !== 'CONTENT' && column !== 'DESCRIPTION' ? '' : value
  }
  const order = dateOrder(rows.map((row) => read(row, 'DATE')))

  const nesting = new Nesting()
  let current: ImportTask | undefined
  for (const [number, row] of rows.entries()) {
    const cell = (column: string) => read(row, column)
    const type = cell('TYPE').toLowerCase()
    const content = cell('CONTENT')
    if (row.some((value) => value.trim() === 'view_style=board')) project.layout = 'board'
    if (type === 'section' && content) {
      project.sections.push(cut(content, 120))
      nesting.clear()
      current = undefined
    } else if (type === 'note' && content && current) {
      const at = Date.parse(cell('DATE'))
      current.comments.push({ content: cut(content, 20_000), at: at || undefined })
    } else if (type === 'task' && content) {
      const notes = [cell('DESCRIPTION')]
      const schedule = readSchedule(cell('DATE'), cell('DATE_LANG'), context.today, order)
      if (!schedule) {
        project.problems.push(`${quote(content)}: the date “${cell('DATE')}” wasn’t understood, so it’s in the description`)
        notes.push(`Date: ${cell('DATE')}`)
      }
      if (cell('DEADLINE')) notes.push(`Deadline: ${cell('DEADLINE')}`)
      if (cell('DURATION')) notes.push(`Duration: ${cell('DURATION')} ${cell('DURATION_UNIT') || 'minute'}${cell('DURATION') === '1' ? '' : 's'}`)
      notes.push(assigned(cell('RESPONSIBLE')))
      const { content: title, labels } = splitLabels(content)
      const priority = Number(cell('PRIORITY'))
      current = newTask(title, notes, { priority: [1, 2, 3, 4].includes(priority) ? priority : 4, labels, ...schedule })
      current.parent = nesting.add(Math.max(Number(cell('INDENT')) || 1, 1), project.tasks.length)
      // Not in every version, but some tools add it.
      const completedAt = cell('COMPLETED_AT') || cell('DATE_COMPLETED')
      if (completedAt || DONE.test(cell('COMPLETED')) || DONE.test(cell('CHECKED')) || DONE.test(cell('STATUS'))) complete(current, readMoment(completedAt, context.today, order))
      if (current.parent === undefined && project.sections.length) current.section = project.sections.length - 1
      project.tasks.push(current)
    } else if (type !== 'meta' && content) {
      const why = type === 'note' ? 'has a note without a task' : type ? `is a “${type}”, which isn’t known` : 'has no type'
      project.problems.push(`Row ${number + 2} ${why}, so it’s left out: ${quote(content)}`)
    }
  }
  openParents(project.tasks)
  return project
}

/** Names of columns, in lowercase without spaces and symbols. */
const COLUMNS = {
  title: ['title', 'content', 'task', 'taskname', 'tasktitle', 'name', 'summary', 'subject', 'todo', 'item'],
  description: ['description', 'notes', 'note', 'details', 'body', 'comment', 'comments'],
  due: ['due', 'duedate', 'dueon', 'dueat', 'duedatetime', 'deadline', 'date', 'enddate'],
  time: ['duetime', 'time'],
  repeat: ['repeat', 'repeats', 'recurrence', 'recurring', 'rrule', 'repeatrule'],
  priority: ['priority', 'importance'],
  labels: ['labels', 'label', 'tags', 'tag', 'categories', 'category', 'contexts', 'context'],
  project: ['project', 'projectname', 'projects', 'list', 'listname', 'folder'],
  section: ['section', 'sectionname', 'sectioncolumn', 'column', 'columnname', 'bucket', 'bucketname', 'group', 'heading'],
  completedAt: ['completedat', 'completedon', 'completeddate', 'completiondate', 'completedtime', 'datecompleted', 'doneat'],
  completed: ['completed', 'complete', 'done', 'isdone', 'iscompleted', 'finished', 'checked'],
  status: ['status', 'state'],
  createdAt: ['createdat', 'created', 'createdon', 'createddate', 'creationdate', 'createdtime', 'datecreated', 'dateadded'],
  id: ['id', 'taskid', 'uid', 'uuid'],
  parent: ['parent', 'parentid', 'parenttask', 'parenttaskid'],
  assignee: ['assignee', 'assignees', 'assignedto', 'responsible'],
}
type Column = keyof typeof COLUMNS

const PRIORITIES: Record<string, number> = {
  p1: 1, urgent: 1, highest: 1, critical: 1, high: 1, p2: 2, medium: 2, normal: 2, moderate: 2, p3: 3, low: 3, lowest: 3, p4: 4, none: 4, no: 4, '': 4,
}
const DONE = /^(1|true|yes|y|x|✓|✔|☑|done|completed?|finished|closed|checked|cancell?ed)$/i

/** Read any table with tasks, by the names of its columns. */
function readRows(path: string, text: string, rows: string[][], context: Context): ImportProject[] {
  const find = (row: string[]) => {
    const names = row.map((name) => name.toLowerCase().replace(/[^\p{L}\d]/gu, ''))
    const found = new Map<Column, number>()
    for (const [column, options] of Object.entries(COLUMNS)) {
      const name = options.find((option) => names.includes(option))
      if (name) found.set(column as Column, names.indexOf(name))
    }
    return found
  }
  // There can be some lines about the file first.
  const header = rows.slice(0, 10).findIndex((row) => find(row).has('title') && (row.length > 1 || rows.every(({ length }) => length === 1)))
  if (header < 0) throw new ImportError(`${quote(fileName(path))} has no column with the names of tasks, such as Title or Task`)
  const columns = find(rows[header])
  const tasks = rows.slice(header + 1)
  const read = (row: string[], column: Column) => row[columns.get(column) ?? -1]?.trim() ?? ''
  const order = dateOrder(tasks.flatMap((row) => (['due', 'completedAt', 'createdAt'] as const).map((column) => read(row, column))))

  const print = fingerprint(text)
  const projects = new Map<string, ImportProject>()
  const file = baseName(path)
  const base = newProject(context, file, `csv:${print}`)
  const used = new Set(columns.values())
  const unused = rows[header].filter((name, index) => name.trim() && !used.has(index) && tasks.some((row) => row[index]?.trim()))
  if (unused.length) base.problems.push(`Columns that aren’t known are left out: ${unused.join(', ')}`)
  if (header) base.problems.push(`${header} ${header === 1 ? 'line' : 'lines'} above the names of the columns ${header === 1 ? 'is' : 'are'} left out`)
  // Numbers only make sense when 1 is the most urgent. Others count the other way around.
  const numbers = tasks.map((row) => read(row, 'priority')).filter((value) => /^\d+$/.test(value)).map(Number)
  const clear = numbers.every((n) => n >= 1 && n <= 4)
  if (!clear) base.problems.push('Priorities are left out, as only 1 to 4 are known, with 1 as the most urgent')

  const found: { project: ImportProject; item: ImportTask; section: string; parent: string; id: string }[] = []
  for (const [number, row] of tasks.entries()) {
    const cell = (column: Column) => read(row, column)
    if (!cell('title')) {
      base.problems.push(`Row ${header + number + 2} has no name, so it’s left out`)
      continue
    }
    const name = cell('project')
    let project = projects.get(name)
    if (!project) {
      project = name ? newProject(context, name, `csv:${print}:${fingerprint(name)}`) : base
      projects.set(name, project)
    }
    const { content, labels } = splitLabels(cell('title'))
    const problem = (text: string) => project.problems.push(`${quote(content)}: ${text}`)
    const notes = [cell('description')]
    const time = cell('time')
    const written = [cell('due'), time].filter(Boolean).join(' ')
    let schedule = readSchedule(written, '', context.today, order)
    if (!schedule || (time && !schedule.due_time)) {
      problem(`the date “${written}” wasn’t understood, so it’s in the description`)
      notes.push(`Date: ${written}`)
      schedule = {}
    }
    const repeat = cell('repeat')
    if (repeat && !/^(no|none|never|false|0)$/i.test(repeat)) {
      const due = schedule.due_date
      const recurrence = /FREQ=/i.test(repeat) ? due && readRule(repeat, due) : readSchedule(/^every/i.test(repeat) ? repeat : `every ${repeat}`, '', due ?? context.today)?.recurrence ?? WORDS[repeat.toLowerCase()]
      if (recurrence) schedule = { ...schedule, due_date: due ?? context.today, recurrence }
      else {
        problem(`the repeat “${repeat}” wasn’t understood, so it’s in the description`)
        notes.push(`Repeats: ${repeat}`)
      }
    }
    notes.push(assigned(cell('assignee')))
    const level = cell('priority').toLowerCase()
    const priority = /^\d+$/.test(level) ? (clear ? Number(level) : 4) : PRIORITIES[level]
    if (!priority) problem(`the priority “${cell('priority')}” isn’t known`)
    const item = newTask(content, notes, {
      ...schedule, priority: priority ?? 4, labels: [...labels, ...cell('labels').split(/[,;|]/)], at: readMoment(cell('createdAt'), context.today, order),
    })
    const completedAt = cell('completedAt') || (columns.has('completed') && readMoment(cell('completed'), context.today, order) ? cell('completed') : '')
    if (completedAt || DONE.test(cell('completed')) || DONE.test(cell('status'))) {
      complete(item, readMoment(completedAt, context.today, order))
    }
    if (cell('id')) item.source = cell('id')
    found.push({ project, item, section: cell('section'), parent: cell('parent'), id: cell('id') })
  }
  if (base.problems.length && !projects.has('')) [...projects.values()][0]?.problems.unshift(...base.problems)
  addNested(found)
  return [...projects.values()]
}

const WORDS: Record<string, string> = { daily: 'FREQ=DAILY', weekly: 'FREQ=WEEKLY', monthly: 'FREQ=MONTHLY', yearly: 'FREQ=YEARLY', annually: 'FREQ=YEARLY' }

/** Add tasks to their projects with parents first, which can be anywhere in the table. */
function addNested(found: { project: ImportProject; item: ImportTask; section: string; parent: string; id: string }[]) {
  // The same names and numbers can be in several projects.
  const places = new Map<ImportProject, { byId: Map<string, number>; byName: Map<string, number> }>()
  found.forEach(({ project, item, id }, index) => {
    if (!places.has(project)) places.set(project, { byId: new Map(), byName: new Map() })
    const { byId, byName } = places.get(project)!
    if (id) byId.set(id, index)
    byName.set(item.task.content, index)
  })
  const parents = found.map(({ project, parent }, index) => {
    if (!parent) return undefined
    const { byId, byName } = places.get(project)!
    const at = byId.get(parent) ?? byName.get(parent)
    if (at === undefined) project.problems.push(`${quote(found[index].item.task.content)}: the task ${quote(parent)} that it is part of isn’t in this project, so it’s on its own`)
    return at !== index ? at : undefined
  })
  // Those that are part of themselves become tasks of their own.
  parents.forEach((parent, index) => {
    const seen = new Set([index])
    for (let up = parent; up !== undefined; up = parents[up]) {
      if (seen.has(up)) {
        parents[index] = undefined
        break
      }
      seen.add(up)
    }
  })
  const below = Map.groupBy(found.keys(), (index) => parents[index])
  const add = (index: number, path: number[]) => {
    const { project, item, section } = found[index]
    if (path.length) item.parent = path.at(-1)
    else if (section) {
      const name = cut(section, 120)
      if (!project.sections.includes(name)) project.sections.push(name)
      item.section = project.sections.indexOf(name)
    }
    const own = [...path, project.tasks.push(item) - 1].slice(0, MAX_LEVELS - 1)
    for (const child of below.get(index) ?? []) add(child, own)
  }
  for (const index of below.get(undefined) ?? []) add(index, [])
  for (const project of new Set(found.map(({ project }) => project))) openParents(project.tasks)
}

// Our own export.

/** Older versions have less in it. */
type Export = Omit<Data, 'comments'> & {
  comments: { task_id: string; user_name: string | null; content: string; created_at: number }[]
  completions?: { task_id: string; due_date: string | null; at: number }[]
  /** Pictures by project, as base64. */
  images?: Record<string, string>
}

/** Settings that are about what was going on at the time, or that follow the browser. */
const TEMPORARY = ['timezone', 'plan_later', 'planned']

function readJson(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    throw new ImportError("This JSON file can’t be read")
  }
}

/** Whether it is ours. Others have some of the same names, but not in the same way. */
function isExport(value: unknown): value is Export {
  const data = value as Partial<Export> | null
  return [data?.projects, data?.sections, data?.tasks, data?.comments].every(Array.isArray) && (!data!.projects!.length || 'layout' in data!.projects![0])
}

function readExport(data: Export, newId: () => string): Import {
  const me = data.user
  const comments = Map.groupBy(data.comments, ({ task_id }) => task_id)
  const completions = data.completions && Map.groupBy(data.completions, ({ task_id }) => task_id)
  const inProject = Map.groupBy(data.tasks, ({ project_id }) => project_id)
  const projects = data.projects.map((source): ImportProject => {
    const { id, name, color, layout, look, archived, is_inbox, favorite, view } = source
    const sections = new Map(data.sections.filter(({ project_id }) => project_id === id).map((section, index) => [section.id, { ...section, index }]))
    const people = new Map((data.members?.[id] ?? []).map((member) => [member.id, member.name]))
    // Parents first.
    const all = inProject.get(id) ?? []
    const known = new Set(all.map((task) => task.id))
    const below = Map.groupBy(all, ({ parent_id }) => (parent_id && known.has(parent_id) ? parent_id : null))
    const tasks = [...(below.get(null) ?? [])]
    for (const task of tasks) tasks.push(...(below.get(task.id) ?? []))
    const indexes = new Map(tasks.map((task, index) => [task.id, index]))
    const read = (task: Task): ImportTask => {
      // Others may not be here, so write down what they had to do.
      const turns = (task.turns ?? []).map((id) => people.get(id) ?? 'someone')
      const mine = !!me?.id && task.assignee_id === me.id
      const other = task.assignee_id && !mine ? people.get(task.assignee_id) : undefined
      const notes = [other && `Assigned to: ${other}`, turns.length > 1 && `Takes turns: ${turns.join(', ')}`].filter(Boolean).join('\n')
      const room = 20_000 - notes.length - 2
      const done = completions && (completions.get(task.id) ?? []).map(({ at, due_date }) => ({ at, due_date }))
      // Chores show when they were last done, also by others.
      if (!task.completed_at && task.last_done_at && !done?.some(({ at }) => at >= task.last_done_at!)) {
        const last = { at: task.last_done_at, due_date: null }
        if (done) done.push(last)
        else return { ...read({ ...task, last_done_at: null }), done: [last] }
      }
      return {
        source: task.id,
        task: {
          content: task.content, priority: task.priority, labels: task.labels, at: task.created_at,
          description: notes ? [cut(task.description, room), notes].filter(Boolean).join('\n\n') : task.description,
          due_date: task.due_date, due_time: task.due_time, recurrence: task.recurrence, wait_until: task.wait_until,
        },
        section: sections.get(task.section_id ?? '')?.index,
        parent: indexes.get(task.parent_id ?? ''),
        waits_for: indexes.get(task.waits_for ?? ''),
        waits_outside: task.waits_for && !known.has(task.waits_for) ? task.waits_for : undefined,
        completed_at: task.completed_at ?? undefined,
        done,
        mine,
        guest_name: task.guest_name ?? undefined,
        comments: (comments.get(task.id) ?? []).map(({ user_name, content, created_at }) => ({
          // Comments become yours, so say who wrote those of others.
          content: user_name === me?.name ? content : cut(`${user_name ?? 'Someone'}: ${content}`, 20_000),
          at: created_at,
        })),
      }
    }
    const image = look?.image ? data.images?.[id] : undefined
    return {
      id: newId(), key: `wobbo:${id}`, inbox: is_inbox, name, color, layout, look: image ? look! : withoutImage(look), image, archived, favorite, view,
      sections: [...sections.values()].map(({ name }) => name),
      archived_sections: [...sections.values()].filter((section) => section.archived).map(({ index }) => index), tasks: tasks.map(read), problems: [],
    }
  })
  const settings = Object.fromEntries(Object.entries(me?.settings ?? {}).filter(([name]) => !TEMPORARY.includes(name)))
  return {
    projects, settings, problems: [],
    labels: (data.labels ?? []).map(({ name, color, favorite }) => ({ name, color, favorite })),
    templates: (data.templates ?? []).map(({ name, data }) => ({ name, data })),
  }
}

// ZIP files.

/** Names and contents of the files in a ZIP file. */
export async function readZip(bytes: Uint8Array<ArrayBuffer>): Promise<[string, Uint8Array<ArrayBuffer>][]> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const broken = () => new ImportError("This ZIP file can’t be read")
  // The list of files is at the end, found through a record after it.
  let end = bytes.length - 22
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--
  if (end < 0) throw broken()
  const files: [string, Uint8Array<ArrayBuffer>][] = []
  try {
    let at = view.getUint32(end + 16, true)
    for (let left = view.getUint16(end + 10, true); left > 0; left--) {
      if (view.getUint32(at, true) !== 0x02014b50) throw broken()
      const method = view.getUint16(at + 10, true)
      const size = view.getUint32(at + 20, true)
      const [name, extra, comment] = [28, 30, 32].map((offset) => view.getUint16(at + offset, true))
      const path = decode(bytes.subarray(at + 46, at + 46 + name))
      // The file itself has a header too, with lengths of its own.
      const local = view.getUint32(at + 42, true)
      const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true)
      const data = bytes.subarray(start, start + size)
      if (method !== 0 && method !== 8) throw broken()
      const body = new Blob([data]).stream()
      files.push([path, new Uint8Array(await new Response(method ? body.pipeThrough(new DecompressionStream('deflate-raw')) : body).arrayBuffer())])
      at += 46 + name + extra + comment
    }
  } catch {
    throw broken()
  }
  return files
}
