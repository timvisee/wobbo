// Makes changes that wait again in a copy of the state from before them. Only for
// the last moment before the app closed, so it knows what people do most.

import { nextOccurrence, ruleAfter } from './recurrence'
import type { Change } from './local'
import type { Data, Task } from './types'

const EMPTY: Omit<Task, 'id' | 'project_id' | 'content' | 'created_by' | 'position' | 'created_at'> = {
  description: '', priority: 4, due_date: null, due_time: null, recurrence: null, assignee_id: null, turns: [], wait_until: null, waits_for: null,
  labels: [], section_id: null, parent_id: null, completed_at: null, comment_count: 0, last_done_at: null, guest_name: null,
}

/** Making a change that is included already doesn't matter. */
export function replay(data: Data, changes: Change[]) {
  for (const { method, path, body, at = 0 } of changes) {
    const [, table, id, action] = path.split('/')
    if (table !== 'tasks') continue
    const task = data.tasks.find((task) => task.id === id)
    const below = (id: string): Task[] => data.tasks.filter(({ parent_id }) => parent_id === id).flatMap((child) => [child, ...below(child.id)])
    if (method === 'POST' && !id) {
      const input = body as Pick<Task, 'id' | 'content'> & Partial<Task>
      if (data.tasks.some((task) => task.id === input.id)) continue
      const position = Math.max(0, ...data.tasks.map(({ position }) => position)) + 1
      const inbox = data.projects.find(({ is_inbox }) => is_inbox)!
      data.tasks.push({ ...EMPTY, project_id: inbox.id, ...input, created_by: data.user!.id, position, created_at: at })
    } else if (!task) {
      continue
    } else if (method === 'PATCH' && !action) {
      Object.assign(task, body)
    } else if (method === 'DELETE' && !action) {
      const deleted = new Set([task, ...below(task.id)])
      data.tasks = data.tasks.filter((task) => !deleted.has(task))
    } else if (method === 'POST' && action === 'complete') {
      const { today, due_date } = body as { today: string; due_date: string | null }
      // Moved on to the next time already.
      if (task.due_date !== due_date) continue
      const next = task.recurrence && task.due_date ? nextOccurrence(task.recurrence, task.due_date, today) : null
      if (next) {
        task.recurrence = ruleAfter(task.recurrence!, task.due_date!, next)
        task.due_date = next
      } else {
        for (const each of [task, ...below(task.id)]) each.completed_at ??= at
      }
    }
  }
}
