// Tasks that wait for a day, or for another task in their project to be done.

import { plainOf } from './prose'
import { addDays, daysBetween, inText } from './dates'
import type { Task } from './types'

type Wait = Pick<Task, 'wait_until' | 'waits_for'>

/** Such as “until Friday” and “until “Buy paint” is done”. Leaves out what is over. */
export function formatWait({ wait_until, waits_for }: Wait, today: string, name: (id: string) => string | undefined): string {
  const other = waits_for && plainOf(name(waits_for) ?? '')
  const date = (wait_until ?? '') > today && inText(wait_until!, today)
  return [date && `until ${date}`, other && `until “${other}” is done`].filter(Boolean).join(' and ')
}

/**
 * Until when the next occurrence of a repeating task waits: as long before its
 * date as this one did. Waiting past the date was for this time only.
 */
export const movedAlong = (wait_until: string | null | undefined, due: string, next: string) =>
  wait_until && wait_until <= due ? addDays(next, -daysBetween(wait_until, due)) : null

/** The tasks that a task can wait for, so without going in circles. */
export function candidates(tasks: Task[], task: Task): Task[] {
  const byId = new Map(tasks.map((each) => [each.id, each]))
  /** Whether a task is part of another one. */
  const within = (from: Task | undefined, to: string) => {
    for (const seen = new Set<string>(); from && !seen.has(from.id); from = byId.get(from.parent_id ?? '')) {
      if (from.id === to) return true
      seen.add(from.id)
    }
    return false
  }
  /** Everything that waits for a task. That includes subtasks of what waits, which are left out along with it. */
  const later = new Set([task.id])
  const next = new Map<string, string[]>()
  for (const { id, parent_id, waits_for } of tasks) for (const on of [parent_id, waits_for]) if (on) next.set(on, [...(next.get(on) ?? []), id])
  for (const id of later) for (const other of next.get(id) ?? []) later.add(other)
  return tasks.filter(
    (other) =>
      other.project_id === task.project_id && other.completed_at === null &&
      !later.has(other.id) && !within(task, other.id),
  )
}
