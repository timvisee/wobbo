// Reads files exported by this app and others, to import them. Others offer:
//
// - CSV files with a project each. Rows are tasks, sections, and notes on the
//   task above. Subtasks follow their parent, with a higher indent.
// - ZIP files with a CSV file for every project.

import { addMonths, daysBetween } from './dates'
import { withoutImage, type Look } from './looks'
import { parse } from './quickadd'
import { MAX_LEVELS, type Data, type Schedule, type Task } from './types'

interface ImportTask {
  task: Partial<Schedule> & { content: string; description?: string; priority?: number; labels?: string[]; at?: number; wait_until?: string | null }
  /** Position in the list of sections. */
  section?: number
  /** Position in the list of tasks. */
  parent?: number
  /** Position in the list of tasks. */
  waits_for?: number
  completed_at?: number
  comments: { content: string; at?: number }[]
}

export interface ImportProject {
  id: string
  inbox: boolean
  name: string
  color: string
  layout: 'list' | 'board'
  look?: Look
  archived: boolean
  sections: string[]
  tasks: ImportTask[]
  /** Dates that are kept as text, because they weren't understood. */
  unclear: string[]
}

export class ImportError extends Error {}

/** Read a file, which can have any number of projects. */
export async function readImport(name: string, bytes: Uint8Array<ArrayBuffer>, today: string, newId: () => string): Promise<ImportProject[]> {
  if (/\.zip$/i.test(name)) {
    const projects = []
    for (const [path, content] of await readZip(bytes)) {
      if (/\.csv$/i.test(path)) projects.push(readProject(path, content, today, newId))
    }
    if (!projects.length) throw new ImportError('There are no CSV files in this ZIP file')
    return projects
  }
  const text = new TextDecoder().decode(bytes)
  if (/\.json$/i.test(name)) return readExport(text, newId)
  return [readProject(name, text, today, newId)]
}

// CSV files.

/** Split into rows and cells. Quoted cells can contain anything. */
export function readCsv(text: string): string[][] {
  const rows: string[][] = [[]]
  for (const [, quoted, plain, end] of text.replace(/^\uFEFF/, '').matchAll(/(?:"((?:[^"]|"")*)"|([^,\r\n]*))(,|\r?\n|\r|$)/g)) {
    rows.at(-1)!.push(quoted !== undefined ? quoted.replaceAll('""', '"') : plain)
    if (end === '') break
    if (end !== ',') rows.push([])
  }
  return rows.filter((row) => row.some((cell) => cell.trim()))
}

/** Cut a name that is too long, which may not end halfway a character. */
const cut = (text: string, length: number) => [...text].slice(0, length).join('').trim()

function readProject(path: string, text: string, today: string, newId: () => string): ImportProject {
  const [header, ...rows] = readCsv(text)
  const columns = (header ?? []).map((name) => name.trim().toUpperCase())
  const file = path.split('/').at(-1)!
  if (!columns.includes('TYPE') || !columns.includes('CONTENT')) {
    throw new ImportError(`“${file}” doesn't look like an exported project, the TYPE and CONTENT columns are missing`)
  }
  // Backups add an ID, such as `Home [2203306141].csv`.
  const name = cut(file.replace(/\.csv$/i, '').replace(/\s*\[\w+\]$/, ''), 120) || 'Imported'
  const project: ImportProject = {
    id: newId(), inbox: /^inbox$/i.test(name), name, color: 'gray', layout: 'list', archived: false, sections: [], tasks: [], unclear: [],
  }

  /** The last task at every level. */
  let nesting: number[] = []
  let current: ImportTask | undefined
  for (const row of rows) {
    const cell = (column: string) => row[columns.indexOf(column)]?.trim() ?? ''
    const type = cell('TYPE').toLowerCase()
    const content = cell('CONTENT')
    if (row.some((value) => value.trim() === 'view_style=board')) project.layout = 'board'
    if (type === 'section' && content) {
      project.sections.push(cut(content, 120))
      nesting = []
      current = undefined
    } else if (type === 'note' && content && current) {
      const at = Date.parse(cell('DATE'))
      current.comments.push({ content: cut(content, 20_000), at: at || undefined })
    } else if (type === 'task' && content) {
      const notes = [cell('DESCRIPTION')]
      const schedule = readSchedule(cell('DATE'), cell('DATE_LANG'), today)
      if (!schedule) {
        project.unclear.push(cell('DATE'))
        notes.push(`Date: ${cell('DATE')}`)
      }
      if (cell('DEADLINE')) notes.push(`Deadline: ${cell('DEADLINE')}`)
      const labels = [...content.matchAll(/(?:^|\s)@([^\s@]+)/g)].map((match) => cut(match[1], 60))
      let title = content.replace(/(^|\s)@[^\s@]+/g, ' ').replace(/\s+/g, ' ').trim() || content
      if ([...title].length > 2000) {
        notes.unshift(title)
        title = cut(title, 2000)
      }
      const priority = Number(cell('PRIORITY'))
      current = {
        task: {
          content: title,
          description: cut(notes.filter(Boolean).join('\n\n'), 20_000),
          priority: priority >= 1 && priority <= 4 ? priority : 4,
          labels,
          ...schedule,
        },
        comments: [],
      }
      // Tasks that are nested too deep join the last level.
      const above = Math.min(Math.max(Number(cell('INDENT')) || 1, 1), MAX_LEVELS) - 1
      nesting = nesting.slice(0, above)
      current.parent = nesting.at(-1)
      if (!nesting.length && project.sections.length) current.section = project.sections.length - 1
      nesting.push(project.tasks.length)
      project.tasks.push(current)
    }
  }
  return project
}

/** Understand a date, which is written out like a user would. */
export function readSchedule(text: string, language: string, today: string): Partial<Schedule> | undefined {
  if (!text) return {}
  const [, date, time] = /^(\d{4}-\d\d-\d\d)(?:[T ](\d\d:\d\d)(?::\d\d(?:\.\d+)?)?)?$/.exec(text) ?? []
  if (date) return { due_date: date, due_time: time }
  // An exact moment, for tasks that are bound to a timezone.
  if (/^\d{4}-\d\d-\d\dT.*(?:Z|[+-]\d\d:?\d\d)$/.test(text) && !Number.isNaN(Date.parse(text))) {
    const at = new Date(text)
    const pad = (n: number) => String(n).padStart(2, '0')
    return {
      due_date: `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`,
      due_time: `${pad(at.getHours())}:${pad(at.getMinutes())}`,
    }
  }
  if (language && language !== 'en') return
  const { content, due_date, due_time, recurrence } = parse(text, { today })
  // Rather keep the text than get half of it wrong.
  if (content || !due_date) return
  // Without a year it may as well be a date that has just passed.
  const passed = !recurrence && !/\d{4}/.test(text) && /^\D+ \d|^\d+\D* \D/.test(text) && daysBetween(today, due_date) > 300
  return { due_date: passed ? addMonths(due_date, -12) : due_date, due_time, recurrence }
}

// Our own export.

type Export = Omit<Data, 'comments'> & { comments: { task_id: string; user_name: string | null; content: string; created_at: number }[] }

function readExport(text: string, newId: () => string): ImportProject[] {
  let data: Export
  try {
    data = JSON.parse(text)
    if (![data.projects, data.sections, data.tasks, data.comments].every(Array.isArray)) throw new Error()
  } catch {
    throw new ImportError("This JSON file isn't an export of Wobbo")
  }
  const comments = Map.groupBy(data.comments, ({ task_id }) => task_id)
  return data.projects.map(({ id, name, color, layout, look, archived, is_inbox }) => {
    const sections = data.sections.filter(({ project_id }) => project_id === id)
    // Parents first.
    const all = data.tasks.filter(({ project_id }) => project_id === id)
    const known = new Set(all.map((task) => task.id))
    const below = Map.groupBy(all, ({ parent_id }) => (parent_id && known.has(parent_id) ? parent_id : null))
    const tasks = [...(below.get(null) ?? [])]
    for (const task of tasks) tasks.push(...(below.get(task.id) ?? []))
    const index = (items: { id: string }[], id: string | null) => {
      const found = items.findIndex((item) => item.id === id)
      return found < 0 ? undefined : found
    }
    const read = (task: Task): ImportTask => ({
      task: {
        content: task.content, description: task.description, priority: task.priority, labels: task.labels, at: task.created_at,
        due_date: task.due_date, due_time: task.due_time, recurrence: task.recurrence, wait_until: task.wait_until,
      },
      section: index(sections, task.section_id),
      parent: index(tasks, task.parent_id),
      waits_for: index(tasks, task.waits_for),
      completed_at: task.completed_at ?? undefined,
      comments: (comments.get(task.id) ?? []).map(({ user_name, content, created_at }) => ({
        // Comments become yours, so say who wrote those of others.
        content: user_name && user_name !== data.user?.name ? `${user_name}: ${content}` : content,
        at: created_at,
      })),
    })
    return { id: newId(), inbox: is_inbox, name, color, layout, look: withoutImage(look), archived, sections: sections.map(({ name }) => name), tasks: tasks.map(read), unclear: [] }
  })
}

// ZIP files.

/** Names and text of the files in a ZIP file. */
export async function readZip(bytes: Uint8Array<ArrayBuffer>): Promise<[string, string][]> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const broken = () => new ImportError("This ZIP file can't be read")
  // The list of files is at the end, found through a record after it.
  let end = bytes.length - 22
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--
  if (end < 0) throw broken()
  const files: [string, string][] = []
  try {
    let at = view.getUint32(end + 16, true)
    for (let left = view.getUint16(end + 10, true); left > 0; left--) {
      if (view.getUint32(at, true) !== 0x02014b50) throw broken()
      const method = view.getUint16(at + 10, true)
      const size = view.getUint32(at + 20, true)
      const [name, extra, comment] = [28, 30, 32].map((offset) => view.getUint16(at + offset, true))
      const path = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + name))
      // The file itself has a header too, with lengths of its own.
      const local = view.getUint32(at + 42, true)
      const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true)
      const data = bytes.subarray(start, start + size)
      if (method !== 0 && method !== 8) throw broken()
      const body = new Blob([data]).stream()
      files.push([path, await new Response(method ? body.pipeThrough(new DecompressionStream('deflate-raw')) : body).text()])
      at += 46 + name + extra + comment
    }
  } catch {
    throw broken()
  }
  return files
}
