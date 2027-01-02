// Turns what happened to tasks into sentences, see `src/activity.rs`.

import { plainOf } from './prose'
import { describeRule, formatDate, formatSchedule, localDate } from './dates'
import { PRIORITY_NAMES } from './priorities'
import type { Schedule } from './types'

interface Change<T> {
  from: T
  to: T
}

export interface Changes {
  content?: Change<string>
  due?: Change<Schedule>
  priority?: Change<number>
  assignee?: Change<{ id: string; name: string } | null>
  labels?: Change<string[]>
  wait_until?: Change<string | null>
  /** These have names. They are empty if it's gone already. */
  section?: Change<string | null>
  parent?: Change<string | null>
  waits_for?: Change<string | null>
  description?: true
  turns?: true
  /** The other project, or null without access to it. */
  project_id?: string | null
  /** For a summary of many tasks. */
  count?: number
  what?: string
}

export interface Entry {
  id: string
  project_id: string
  task_id: string | null
  /** Has no ID for people without an account. */
  user: { id: string | null; name: string } | null
  at: number
  kind: string
  content: string
  changes: Changes
  task: 'open' | 'completed' | 'trash' | 'gone'
}

export interface Page {
  items: Entry[]
  next_cursor: string | null
}

export interface Context {
  today: string
  /** The user who is looking at it. */
  me?: string
  projectName: (id: string) => string | undefined
}

const quote = (name: string) => `“${name}”`
const list = (parts: string[]) => (parts.length < 2 ? parts.join('') : `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}`)

const when = (schedule: Schedule, today: string) => {
  const text = formatSchedule(schedule, today)
  return /^(Today|Tomorrow|Yesterday)/.test(text) ? text[0].toLowerCase() + text.slice(1) : text
}

/** For example “moved it to Friday” and “made it repeat every week”. */
function changedDate({ from, to }: Change<Schedule>, today: string): string[] {
  const parts: string[] = []
  if (from.due_date !== to.due_date || from.due_time !== to.due_time) {
    if (!to.due_date) parts.push('removed its date')
    else parts.push(`${from.due_date ? 'moved it to' : 'scheduled it for'} ${when(to, today)}`)
  }
  if (from.recurrence !== to.recurrence && (to.recurrence || to.due_date)) {
    parts.push(to.recurrence ? `made it repeat ${describeRule(to.recurrence)}` : 'stopped it from repeating')
  }
  return parts
}

/** What someone did, such as “renamed it”. */
export function changed(changes: Changes, { today, me }: Context): string[] {
  const { content, due, priority, assignee, labels, wait_until, section, parent, waits_for, description, turns } = changes
  const parts: string[] = []
  if (content) parts.push(`renamed it from ${quote(plainOf(content.from))} to ${quote(plainOf(content.to))}`)
  if (due) parts.push(...changedDate(due, today))
  if (priority) parts.push(priority.to === 4 ? 'removed its priority' : `set its priority to ${PRIORITY_NAMES[priority.to].toLowerCase()}`)
  if (assignee) parts.push(assignee.to ? `assigned it to ${assignee.to.id === me ? 'you' : assignee.to.name}` : 'unassigned it')
  if (labels) {
    const added = labels.to.filter((label) => !labels.from.includes(label))
    const removed = labels.from.filter((label) => !labels.to.includes(label))
    if (added.length) parts.push(`added ${added.map((label) => `@${label}`).join(' ')}`)
    if (removed.length) parts.push(`removed ${removed.map((label) => `@${label}`).join(' ')}`)
  }
  if (section) parts.push(section.to === null ? 'moved it out of its section' : section.to ? `moved it to the section ${quote(section.to)}` : 'moved it to another section')
  if (parent) parts.push(parent.to === null ? 'made it a task of its own' : parent.to ? `made it part of ${quote(parent.to)}` : 'made it part of another task')
  if (wait_until) parts.push(wait_until.to ? `hid it until ${when({ due_date: wait_until.to, due_time: null, recurrence: null }, today)}` : 'stopped hiding it until a date')
  if (waits_for) parts.push(waits_for.to === null ? 'made it no longer wait for another task' : waits_for.to ? `made it wait for ${quote(waits_for.to)}` : 'made it wait for another task')
  if (description) parts.push('changed its description')
  if (turns) parts.push('changed who takes turns')
  return parts
}

/** What happened, to go after the name of who did it. */
export function describe(entry: Entry, context: Context): string {
  const { kind, changes } = entry
  const other = changes.project_id ? context.projectName(changes.project_id) : undefined
  switch (kind) {
    case 'added': return 'added it'
    case 'deleted': return 'deleted it'
    case 'restored': return 'took it out of the trash'
    case 'reopened': return 'reopened it'
    case 'commented': return 'commented on it'
    case 'moved_here': return `moved it here from ${other ?? 'another project'}`
    case 'moved_away': return `moved it to ${other ?? 'another project'}`
    case 'summary': return `${changes.what ?? 'changed'} ${changes.count} tasks`
    case 'completed': {
      const { due, assignee } = changes
      const next = [due?.to.due_date && when(due.to, context.today), assignee?.to && (assignee.to.id === context.me ? 'your turn' : `${assignee.to.name}’s turn`)].filter(Boolean)
      return `completed it${next.length ? `, next ${/^[\dA-Z]/.test(String(next[0])) && due?.to.due_date ? 'on ' : ''}${next.join(', ')}` : ''}`
    }
    default: return list(changed(changes, context)) || 'changed it'
  }
}

export const who = ({ user }: Entry, me?: string) => (user ? (user.id !== null && user.id === me ? 'You' : user.name) : 'Someone')


const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' })

/** How long ago, as a date after a day or two. */
export function ago(at: number, now: number, today: string): string {
  const minutes = Math.floor((now - at) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return relative.format(-minutes, 'minute')
  const date = localDate(at)
  if (date === today) return relative.format(-Math.floor(minutes / 60), 'hour')
  const text = formatDate(date, today)
  return text === 'Yesterday' ? 'yesterday' : text
}

/** Put the latest page before what was loaded already. */
export function merge<T extends { items: { id: string }[]; next_cursor: string | null }>(loaded: T | undefined, latest: T): T {
  const last = latest.items.at(-1)
  // Without overlap there would be a gap.
  if (!loaded || !last || !latest.next_cursor || !loaded.items.some(({ id }) => id === last.id)) return latest
  const older = loaded.items.slice(loaded.items.findIndex(({ id }) => id === last.id) + 1)
  return older.length ? { ...latest, items: [...latest.items, ...older], next_cursor: loaded.next_cursor } : latest
}

/** The same thing that someone did to several tasks after each other. */
export interface Group {
  /** Of the latest one. */
  id: string
  text: string
  entries: Entry[]
}

const HOUR = 3_600_000

/** Only gave it another day, as happens to a lot of tasks when plans change. */
const isMoved = ({ kind, changes: { due, ...others } }: Entry) =>
  kind === 'changed' && !!due?.from.due_date && !!due.to.due_date && due.from.due_date !== due.to.due_date && due.from.recurrence === due.to.recurrence && !Object.keys(others).length

/** What someone did many times in a row goes together, such as adding a whole list. */
export function grouped(entries: Entry[], context: Context, most = 3): Group[] {
  const groups: (Group & { key: string })[] = []
  for (const entry of entries) {
    const text = describe(entry, context)
    // When it comes back, or the day it moved to, can differ.
    const same = entry.kind === 'completed' ? 'completed it' : isMoved(entry) ? 'moved it to another day' : text
    const key = `${entry.user?.id ?? entry.user?.name} ${entry.project_id} ${same}`
    const group = groups.at(-1)
    // Only sentences that can be about several tasks, such as “moved it to Friday”.
    if (group?.key === key && entry.task_id && /^\w+ it\b/.test(same) && !/\bit.*\bits?\b/.test(same) && group.entries.at(-1)!.at - entry.at < HOUR) group.entries.push(entry)
    else groups.push({ id: entry.id, key, text: same, entries: [entry] })
  }
  return groups.flatMap(({ key: _, ...group }) => {
    const { entries } = group
    if (entries.length <= most) return entries.map((entry) => ({ id: entry.id, text: describe(entry, context), entries: [entry] }))
    const first = describe(entries[0], context)
    const base = isMoved(entries[0]) && entries.every((entry) => describe(entry, context) === first) ? first : group.text
    // The same task may be in there more than once.
    const count = new Set(entries.map(({ task_id }) => task_id)).size
    return [{ ...group, text: base.replace(/\bit\b/, count === 1 ? 'a task' : `${count} tasks`) }]
  })
}
