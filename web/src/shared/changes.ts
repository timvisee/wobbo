// What a guest did. These are applied to what the server sent last, until the
// server knows about them too. Applying one twice does no harm.

import type { Look } from '../lib/looks'
import { nextOccurrence, ruleAfter } from '../lib/recurrence'
import type { Schedule } from '../lib/types'

export interface GuestTask extends Schedule {
  id: string
  section_id: string | null
  parent_id: string | null
  content: string
  description: string
  priority: number
  labels: string[]
  completed_at: number | null
  guest_name: string | null
}

export interface View {
  title: string
  can: { view: boolean; add: boolean; change: boolean; complete: boolean; clear?: boolean; done?: boolean }
  /** For the owner, who may be in another time zone. */
  today: string
  /** Theirs, to know the day without a connection. Not in what older versions stored. */
  timezone?: string
  accent: string | null
  /** Someone who tries out Wobbo made it, so it can say anything. */
  demo_until?: number | null
  /** The look of the project, without its picture. */
  look?: Look | null
  sections: { id: string; name: string }[]
  tasks: GuestTask[]
  /** Who is signed in to this browser. Not part of later updates. */
  user?: { id: string; name: string } | null
}

export type Details = Partial<Omit<GuestTask, 'id' | 'completed_at' | 'guest_name'>>

/** What someone is changing about a task, as in the fields. */
export interface Draft {
  id: string
  input: { [name: string]: string | number }
}

/** `by` is the name of the guest. */
export type Change = {
  /** To tell changes apart, also between tabs. */
  key?: string
  /** The account to do this with, in case someone else signs in before it's sent. */
  as?: string
} & (
  | { kind: 'add'; id: string; at: number; guest_name: string; input: Details & { content: string } }
  | { kind: 'edit'; id: string; input: Details; by?: string }
  | { kind: 'complete'; id: string; at: number; due_date: string | null; /** Takes back a `reopen`. */ again?: boolean; by?: string }
  /** Delete what is checked off. */
  | { kind: 'clear'; id: ''; ids: string[]; by?: string }
  | { kind: 'reopen'; id: string; due_date: string | null; by?: string }
)

/** How to tell the server. */
export function toRequest(change: Change): [method: string, path: string, body: unknown] {
  const task = `/tasks/${change.id}`
  if (change.kind === 'add') return ['POST', '/tasks', { ...change.input, id: change.id, at: change.at, guest_name: change.guest_name }]
  if (change.kind === 'edit') return ['PATCH', task, { ...change.input, by: change.by }]
  if (change.kind === 'complete') return ['POST', `${task}/complete`, { due_date: change.due_date, at: change.at, again: change.again, by: change.by }]
  if (change.kind === 'clear') return ['POST', '/tasks/clear', { ids: change.ids, by: change.by }]
  return ['POST', `${task}/reopen`, { due_date: change.due_date, by: change.by }]
}

export function below(tasks: GuestTask[], id: string): GuestTask[] {
  return tasks.filter((task) => task.parent_id === id).flatMap((task) => [task, ...below(tasks, task.id)])
}

export function applyChanges(view: View, changes: Change[]): View {
  let tasks = view.tasks.map((task) => ({ ...task }))
  for (const change of changes) {
    if (change.kind === 'clear') {
      const gone = new Set(change.ids.filter((id) => tasks.some((task) => task.id === id && task.completed_at !== null)))
      for (const id of [...gone]) for (const task of below(tasks, id)) gone.add(task.id)
      tasks = tasks.filter(({ id }) => !gone.has(id))
      continue
    }
    const task = tasks.find(({ id }) => id === change.id)
    if (change.kind === 'add') {
      const { id, guest_name, input } = change
      if (!task) tasks.push({ section_id: null, parent_id: null, description: '', priority: 4, due_date: null, due_time: null, recurrence: null, labels: [], ...input, id, guest_name, completed_at: null })
    } else if (!task) {
      continue
    } else if (change.kind === 'edit') {
      Object.assign(task, change.input)
      if (!task.due_date) task.due_time = task.recurrence = null
    } else if (change.kind === 'complete') {
      if (task.completed_at !== null || task.due_date !== change.due_date) continue
      const next = !change.again && task.recurrence && task.due_date ? nextOccurrence(task.recurrence, task.due_date, view.today) : null
      if (next) Object.assign(task, { due_date: next, recurrence: ruleAfter(task.recurrence!, task.due_date!, next) })
      else for (const item of [task, ...below(tasks, task.id)]) item.completed_at ??= change.at
    } else if (task.completed_at !== null) {
      const at = task.completed_at
      for (const item of [task, ...below(tasks, task.id)]) if (item.completed_at === at) item.completed_at = null
      for (let up = tasks.find(({ id }) => id === task.parent_id); up; up = tasks.find(({ id }) => id === up!.parent_id)) up.completed_at = null
    } else if (change.due_date) {
      task.due_date = change.due_date
    }
  }
  // Without what was just checked off, when that isn't meant to be shown.
  if (view.can.done === false) tasks = tasks.filter(({ completed_at }) => completed_at === null)
  return { ...view, tasks }
}
