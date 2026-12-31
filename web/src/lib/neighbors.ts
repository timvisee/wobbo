// Which tasks come before and after the open one. That is the order of the page
// behind it, from when the first was opened, so that changing a task doesn't
// make you end up somewhere else.

import { taskRows } from './selection.svelte'
import { connection } from './sync.svelte'
import { subtasksOf, task as findTask } from './store.svelte'

let order: string[] = []
/** Whether that has the latest tasks, rather than what this device remembered. */
let latest = false
let open = false

/** Call when a task opens. Returns whether another one was open right before it. */
export function onTaskOpened(): boolean {
  const another = open
  open = true
  return another
}
/** Call when the last task closes. */
export function onTasksClosed() {
  open = false
  order = []
}

export function neighborsOf(id: string): { previous?: string; next?: string } {
  if (!order.includes(id) || !latest) {
    order = [...new Set(taskRows().map((row) => row.dataset.task!))]
    latest = connection.loaded
  }
  // Subtasks that are folded in the list have each other.
  const parent = findTask(id)?.parent_id
  const ids = order.includes(id) ? order : parent ? subtasksOf(parent).map(({ id }) => id) : []
  const at = ids.indexOf(id)
  if (at < 0) return {}
  const isOpen = (id: string) => findTask(id)?.completed_at === null
  return { previous: ids.slice(0, at).findLast(isOpen), next: ids.slice(at + 1).find(isOpen) }
}
