// Several tasks can be selected, to change them all at once.

import { SvelteSet } from 'svelte/reactivity'
import { store } from './store.svelte'
import type { Task } from './types'

const selected = new SvelteSet<string>()
/** Where a range starts. */
let anchor: string | undefined

export const isSelected = (id: string) => selected.has(id)

/** The selected tasks that still exist and are open. */
export const selectedTasks = (): Task[] =>
  selected.size ? store.tasks.filter((task) => selected.has(task.id) && task.completed_at === null) : []

/** What an action on this task applies to: the entire selection if it is part of that. */
export const targetsOf = (task: Task): Task[] => (selected.has(task.id) ? selectedTasks() : [task])

export function clearSelection() {
  selected.clear()
  anchor = undefined
}

/** The tasks on screen, from top to bottom. */
export const taskRows = () => [...document.querySelectorAll<HTMLElement>('main [data-task]')]

export function toggleSelected(id: string) {
  if (!selected.delete(id)) selected.add(id)
  anchor = id
}

/** Select everything between where the range started and this task. */
export function selectRange(id: string, { from, add = false }: { from?: string; add?: boolean } = {}) {
  const ids = taskRows().map((row) => row.dataset.task!)
  // The start may be gone from the screen.
  if (!anchor || !ids.includes(anchor)) anchor = from && ids.includes(from) ? from : id
  const [first, last] = [ids.indexOf(anchor), ids.indexOf(id)].sort((a, b) => a - b)
  if (!add) selected.clear()
  for (const each of ids.slice(first, last + 1)) selected.add(each)
}
