// Tasks that wait for a day, or for another task to be done.

import { plainOf } from './prose'
import { addDays, daysBetween, inText } from './dates'
import type { Task } from './types'

type Wait = Pick<Task, 'wait_until' | 'waits_for'>

/** Such as “until Friday” and “until “Buy paint” is done”. Leaves out what is over. The name is `null` for a task that can't be seen. */
export function formatWait({ wait_until, waits_for }: Wait, today: string, name: (id: string) => string | null | undefined): string {
  const named = waits_for ? name(waits_for) : undefined
  const other = named === null ? 'a task in another project' : named && `“${plainOf(named)}”`
  const date = (wait_until ?? '') > today && inText(wait_until!, today)
  return [date && `until ${date}`, other && `until ${other} is done`].filter(Boolean).join(' and ')
}

/**
 * Until when the next occurrence of a repeating task waits: as long before its
 * date as this one did. Waiting past the date was for this time only.
 */
export const movedAlong = (wait_until: string | null | undefined, due: string, next: string) =>
  wait_until && wait_until <= due ? addDays(next, -daysBetween(wait_until, due)) : null

/** Tells for each task whether this one can wait for it, so without going in circles. */
export function waitable(tasks: readonly Task[], task: Task): (other: Task) => boolean {
  const byId = new Map(tasks.map((each) => [each.id, each]))
  /** What it is part of. */
  const above = new Set<string>()
  for (let at: Task | undefined = task; at && !above.has(at.id); at = byId.get(at.parent_id ?? '')) above.add(at.id)
  /** Everything that waits for it. That includes subtasks of what waits, which are left out along with it. */
  const later = new Set([task.id])
  const next = new Map<string, string[]>()
  for (const { id, parent_id, waits_for } of tasks)
    for (const on of [parent_id, waits_for]) {
      if (!on) continue
      const known = next.get(on)
      if (known) known.push(id)
      else next.set(on, [id])
    }
  for (const id of later) for (const other of next.get(id) ?? []) later.add(other)
  return (other) => other.completed_at === null && !later.has(other.id) && !above.has(other.id)
}
