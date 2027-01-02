// Several tasks can be selected, to change them all at once.

import { tick } from 'svelte'
import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { gone } from './actions'
import { store } from './store.svelte'
import type { Task } from './types'

const selected = new SvelteSet<string>()
/** Where a range starts. A task can be on the page more than once. */
let anchor: { id: string; row?: HTMLElement } | undefined

export const isSelected = (id: string) => selected.has(id)

/** The selected tasks that still exist and are open. */
export const selectedTasks = (): Task[] =>
  selected.size ? store.tasks.filter((task) => selected.has(task.id) && task.completed_at === null) : []

/** What an action on this task applies to: the entire selection if it is part of that. */
export const targetsOf = (task: Task): Task[] => (selected.has(task.id) ? selectedTasks() : [task])

export function clearSelection() {
  selected.clear()
  completed.clear()
  choosing = false
  anchor = undefined
}

/** The tasks on screen, from top to bottom. */
export const taskRows = () => [...document.querySelectorAll<HTMLElement>('main [data-task]')]

export function toggleSelected(id: string, row?: HTMLElement) {
  completed.clear()
  choosing = false
  if (!selected.delete(id)) selected.add(id)
  anchor = { id, row }
}

/** Select everything between where the range started and the task in this row. */
export function selectRange(row: HTMLElement, { from, add = false }: { from?: HTMLElement; add?: boolean } = {}) {
  const rows = taskRows()
  const ids = rows.map((row) => row.dataset.task!)
  const to = rows.indexOf(row)
  let start = anchor?.row ? rows.indexOf(anchor.row) : -1
  // It can be in another row by now. The closest one, if there are several.
  if (start < 0 && anchor) for (const [i, id] of ids.entries()) if (id === anchor.id && (start < 0 || Math.abs(i - to) < Math.abs(start - to))) start = i
  // Or gone from the screen.
  if (start < 0) {
    start = from && rows.includes(from) ? rows.indexOf(from) : to
    anchor = { id: ids[start], row: rows[start] }
  }
  const [first, last] = [start, to].sort((a, b) => a - b)
  completed.clear()
  choosing = false
  if (!add) selected.clear()
  for (const each of ids.slice(first, last + 1)) selected.add(each)
}

// Completed tasks are selected apart from the others, as less can be done with them.
// Most of them aren't part of the state, so this keeps the tasks themselves.
const completed = new SvelteMap<string, Task>()
let completedAnchor: string | undefined
/** Whether clicking on completed tasks selects them, without holding a key. */
let choosing = $state(false)

export const isChoosing = () => choosing
export const isSelectedCompleted = (id: string) => completed.has(id)

/** Those that weren't deleted or reopened meanwhile. */
export const selectedCompleted = (): Task[] =>
  [...completed.values()].filter(({ id }) => !gone.has(id) && !store.tasks.some((task) => task.id === id && task.completed_at === null))

/** Start selecting completed tasks, possibly with the first one. */
export function startChoosing(task?: Task) {
  clearSelection()
  choosing = true
  if (task) toggleCompleted(task)
}

/** Which task each row is about. */
const rows = new WeakMap<HTMLElement, Task>()
export const completedRow = (task: Task) => (element: HTMLElement) => void rows.set(element, task)
export const completedRows = () => [...document.querySelectorAll<HTMLElement>('main [data-completed]')]
export const taskOfRow = (row: HTMLElement) => rows.get(row)

export function toggleCompleted(task: Task) {
  selected.clear()
  if (!completed.delete(task.id)) completed.set(task.id, task)
  completedAnchor = task.id
}

export function selectCompletedRange(id: string, { from, add = false }: { from?: string; add?: boolean } = {}) {
  const all = completedRows()
  const ids = all.map((row) => row.dataset.completed!)
  // An earlier start only counts while something is selected.
  if (!completed.size || !completedAnchor || !ids.includes(completedAnchor)) completedAnchor = from && ids.includes(from) ? from : id
  const [first, last] = [ids.indexOf(completedAnchor), ids.indexOf(id)].sort((a, b) => a - b)
  selected.clear()
  if (!add) completed.clear()
  for (const row of all.slice(first, last + 1)) {
    const task = rows.get(row)
    if (task) completed.set(task.id, task)
  }
}

/** What shows the rest of a list that isn't there entirely, by an element at its end. */
export const unshown = new Map<Element, () => void>()

/** Once some are selected, select all on the page. Returns how many that are by then. */
export async function selectAll(): Promise<number> {
  for (const [end, show] of unshown) if (end.closest('main')) show()
  await tick()
  if (selected.size) for (const row of taskRows()) selected.add(row.dataset.task!)
  else if (completed.size || choosing) {
    for (const row of completedRows()) {
      const task = rows.get(row)
      if (task) completed.set(task.id, task)
    }
  }
  return selected.size || completed.size
}
