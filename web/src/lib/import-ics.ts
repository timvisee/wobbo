// Reads tasks (VTODO) from iCalendar files, see RFC 5545. RFC 7986 adds the name.

import { addDays, makeDate } from './dates'
import { ImportError, atMoment, baseName, cut, fingerprint, newProject, newTask, openParents, quote, readRule, type Context, type ImportProject, type ImportTask } from './importing'
import { MAX_LEVELS } from './types'

interface Property {
  name: string
  params: Record<string, string>
  value: string
}

/** Read a line, such as `DUE;TZID="Europe/Amsterdam":20270105T090000`. */
function readLine(line: string): Property | undefined {
  const match = /^([\w-]+)((?:;[\w-]+=(?:"[^"]*"|[^";:,]*)(?:,(?:"[^"]*"|[^";:,]*))*)*):(.*)$/s.exec(line)
  if (!match) return
  const params: Record<string, string> = {}
  for (const [, name, value] of match[2].matchAll(/;([\w-]+)=((?:"[^"]*"|[^";])*)/g)) params[name.toUpperCase()] = value.replaceAll('"', '')
  return { name: match[1].toUpperCase(), params, value: match[3] }
}

const unescape = (text: string) => text.replace(/\\([nN\\,;])/g, (_, char) => (/n/i.test(char) ? '\n' : char))
/** Split at commas, except for those that are part of the text. */
const list = (text: string) => (text.match(/(?:\\.|[^\\,])+/gs) ?? []).map((item) => unescape(item).trim())

interface When {
  date: string
  time?: string
}

/** Times in a timezone stay as they are, as 9:00 is 9:00 everywhere here. Those in UTC become local. */
function readWhen(property: Property | undefined): When | undefined {
  const [, year, month, day, hours, minutes, seconds, utc] = /^(\d{4})(\d\d)(\d\d)(?:T(\d\d)(\d\d)(\d\d)(Z)?)?$/i.exec(property?.value.trim() ?? '') ?? []
  const date = year && makeDate(Number(year), Number(month), Number(day))
  if (!date || Number(hours ?? 0) > 23 || Number(minutes ?? 0) > 59) return
  if (!utc) return { date, time: hours && `${hours}:${minutes}` }
  const { due_date, due_time } = atMoment(new Date(`${date}T${hours}:${minutes}:${seconds === '60' ? '59' : seconds}Z`))
  return { date: due_date, time: due_time }
}

const moment = (property: Property | undefined) => {
  const when = readWhen(property)
  return when && new Date(`${when.date}T${when.time ?? '12:00'}`).getTime()
}

/** Add a duration such as `P1DT2H`. */
function later({ date, time }: When, duration: string): When | undefined {
  const match = /^\+?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:\d+S)?)?$/i.exec(duration.trim())
  if (!match) return
  const [weeks, days, hours, minutes] = match.slice(1).map((n) => Number(n ?? 0))
  if (!time) return { date: addDays(date, weeks * 7 + days) }
  const [hour, minute] = time.split(':').map(Number)
  const total = hour * 60 + minute + hours * 60 + minutes
  const pad = (n: number) => String(n).padStart(2, '0')
  return { date: addDays(date, weeks * 7 + days + Math.floor(total / 1440)), time: `${pad(Math.floor((total % 1440) / 60))}:${pad(total % 60)}` }
}

export function readCalendar(path: string, text: string, context: Context): ImportProject[] {
  if (!/^\s*BEGIN:VCALENDAR/i.test(text)) throw new ImportError(`${quote(baseName(path))} isn't a calendar file`)
  const projects: ImportProject[] = []
  // Long lines continue on the next one, which then starts with a space.
  const lines = text.replace(/(?:\r\n|\n|\r)[ \t]/g, '').split(/\r\n|\n|\r/)
  const open: string[] = []
  let name = ''
  let todos: Property[][] = []
  const skipped: Record<string, number> = {}
  let broken = 0
  for (const line of lines) {
    if (!line.trim()) continue
    const property = readLine(line)
    if (!property) {
      broken++
      continue
    }
    const what = property.value.trim().toUpperCase()
    if (property.name === 'BEGIN') {
      open.push(what)
      if (what === 'VTODO') todos.push([])
      else if (open.length === 2 && what !== 'VTIMEZONE') skipped[what] = (skipped[what] ?? 0) + 1
    } else if (property.name === 'END') {
      const at = open.lastIndexOf(what)
      if (at >= 0) open.length = at
    } else if (open.at(-1) === 'VTODO') todos.at(-1)!.push(property)
    // Files can have several calendars, which are usually parts of the same.
    else if (open.length === 1 && /^(X-WR-CALNAME|NAME)$/.test(property.name)) name ||= unescape(property.value)
  }

  const project = newProject(context, name || baseName(path), `ics:${fingerprint(text)}`)
  if (skipped.VEVENT) project.problems.push(`${skipped.VEVENT} ${skipped.VEVENT === 1 ? 'event is' : 'events are'} left out, only tasks are imported`)
  if (skipped.VJOURNAL) project.problems.push(`${skipped.VJOURNAL} ${skipped.VJOURNAL === 1 ? 'note is' : 'notes are'} left out, only tasks are imported`)
  if (broken) project.problems.push(`${broken} ${broken === 1 ? "line isn't" : "lines aren't"} valid and left out`)
  readTodos(todos, project, context)
  projects.push(project)
  return projects
}

function readTodos(todos: Property[][], project: ImportProject, { today }: Context) {
  const found: { uid?: string; parent?: string; order: number; item: ImportTask }[] = []
  const parents = new Map<string, string>()
  for (const properties of todos) {
    const get = (name: string) => properties.find((property) => property.name === name)
    const all = (name: string) => properties.filter((property) => property.name === name)
    const text = (name: string) => unescape(get(name)?.value ?? '').trim()
    const content = text('SUMMARY') || text('DESCRIPTION').split('\n')[0] || 'Untitled'
    const problem = (text: string) => project.problems.push(`${quote(content)}: ${text}`)
    if (get('RECURRENCE-ID')) {
      problem('a change to one time that it repeats is left out')
      continue
    }
    const notes = [text('DESCRIPTION'), text('LOCATION') && `Location: ${text('LOCATION')}`, get('URL')?.value.trim() ?? '']

    const start = readWhen(get('DTSTART'))
    let due = readWhen(get('DUE'))
    if (start && !due && get('DURATION')) due = later(start, get('DURATION')!.value)
    for (const date of ['DUE', 'DTSTART']) {
      if (!get(date) || readWhen(get(date))) continue
      problem(`the date “${get(date)!.value}” wasn't understood, so it's in the description`)
      notes.push(`Date: ${get(date)!.value}`)
    }
    let recurrence: string | undefined
    const rule = get('RRULE')?.value
    if (rule) {
      // A repeating task needs a date here.
      due ??= start
      recurrence = due && readRule(rule, due.date)
      if (!recurrence) {
        problem("how it repeats isn't possible here, so it's in the description")
        notes.push(`Repeats: ${rule}`)
      }
      if (get('EXDATE') || get('RDATE') || all('RRULE').length > 1) problem('exceptions to how it repeats are left out')
    }
    if (get('ATTACH')) problem('attachments are left out')

    // 0 is undefined, 1 to 4 high, 5 medium, and 6 to 9 low.
    const level = Number(get('PRIORITY')?.value ?? 0)
    const priority = level >= 1 && level <= 4 ? 1 : level === 5 ? 2 : level >= 6 && level <= 9 ? 3 : 4
    const item = newTask(content, notes, {
      priority,
      labels: all('CATEGORIES').flatMap(({ value }) => list(value)),
      at: moment(get('CREATED')) ?? moment(get('DTSTAMP')),
      due_date: due?.date, due_time: due?.time, recurrence,
      // Starting later is what waiting is for. In the past it doesn't matter anymore.
      wait_until: start && start.date > today && start.date !== due?.date ? start.date : undefined,
    })
    item.comments = all('COMMENT').map(({ value }) => ({ content: cut(unescape(value), 20_000) })).filter(({ content }) => content)
    const status = text('STATUS').toUpperCase()
    if (status ? status === 'COMPLETED' || status === 'CANCELLED' : get('COMPLETED') || get('PERCENT-COMPLETE')?.value.trim() === '100') {
      const at = moment(get('COMPLETED'))
      item.completed_at = at ?? moment(get('LAST-MODIFIED')) ?? Date.now()
      // Without a date it would count for today.
      if (!at || status === 'CANCELLED') item.done = []
      if (status === 'CANCELLED') problem('was cancelled, so it becomes a completed task')
    }

    const uid = get('UID')?.value.trim()
    let parent: string | undefined
    for (const { params, value } of all('RELATED-TO')) {
      const type = (params.RELTYPE ?? 'PARENT').toUpperCase()
      if (type === 'PARENT') parent ??= value.trim()
      if (type === 'CHILD' && uid) parents.set(value.trim(), uid)
    }
    // Not part of the standard, but common for the order that someone chose.
    const order = Number(get('X-APPLE-SORT-ORDER')?.value || Infinity)
    if (uid) item.source = uid
    found.push({ uid, parent, order: Number.isNaN(order) ? Infinity : order, item })
  }

  // Put parents first. The first with an ID is the one that others mean.
  if (found.some(({ order }) => order !== Infinity)) found.sort((a, b) => (a.order === b.order ? 0 : a.order - b.order))
  const byId = new Map<string, (typeof found)[number]>()
  for (const todo of found) if (todo.uid && !byId.has(todo.uid)) byId.set(todo.uid, todo)
  const above = (todo: (typeof found)[number]) => byId.get(todo.parent ?? (todo.uid && parents.get(todo.uid)) ?? '')
  const placed = new Map<(typeof found)[number], { index: number; path: number[] }>()
  const place = (todo: (typeof found)[number]): { index: number; path: number[] } => {
    // Go up first, without getting lost in a circle.
    const chain = [todo]
    for (let up = above(todo); up && !placed.has(up) && !chain.includes(up); up = above(up)) chain.push(up)
    for (const next of chain.reverse()) {
      const parent = placed.get(above(next)!)
      const path = (parent ? [...parent.path, parent.index] : []).slice(0, MAX_LEVELS - 1)
      if (path.length) next.item.parent = path.at(-1)
      placed.set(next, { index: project.tasks.push(next.item) - 1, path })
    }
    return placed.get(todo)!
  }
  for (const todo of found) if (!placed.has(todo)) place(todo)
  openParents(project.tasks)
}
