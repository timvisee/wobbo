// Control the tasks on screen with the keyboard.

import { completeTasks, deleteTasks, updateTasks } from './actions'
import { clearSelection, selectRange, selectedTasks, taskRows } from './selection.svelte'
import { task as findTask } from './store.svelte'

const focus = (row?: HTMLElement) => {
  row?.querySelector<HTMLElement>('[data-open]')?.focus()
  row?.scrollIntoView({ block: 'nearest' })
}

/** Handle a key, returning whether it meant something. */
export function onTaskKey(event: KeyboardEvent): boolean {
  const all = taskRows()
  const row = document.activeElement?.closest<HTMLElement>('main [data-task]') ?? undefined
  const index = row ? all.indexOf(row) : -1
  const { key } = event
  const selection = selectedTasks()

  const down = key === 'j' || key === 'ArrowDown'
  if (down || key === 'k' || key === 'ArrowUp') {
    if (!all.length) return false
    const next = all[down ? Math.min(index + 1, all.length - 1) : Math.max(index - 1, 0)]
    if (event.shiftKey) selectRange(next.dataset.task!, { from: row?.dataset.task })
    focus(next)
  } else if (key === 'Escape') {
    if (!selection.length) return false
    clearSelection()
  } else {
    const task = findTask(row?.dataset.task ?? null)
    const tasks = selection.length ? selection : task ? [task] : []
    if (!tasks.length) return false
    /** Do something that takes the tasks away, and continue with the next one. */
    const remove = (action: () => void) => {
      const gone = new Set(tasks.map(({ id }) => id))
      const stays = (row: HTMLElement) => !gone.has(row.dataset.task!)
      focus(all.slice(index + 1).find(stays) ?? all.slice(0, Math.max(index, 0)).findLast(stays))
      action()
      clearSelection()
    }
    if (key === 'e' || key === 'x') remove(() => completeTasks(tasks))
    else if (key === 'Delete') remove(() => deleteTasks(tasks))
    else if (key === 'd') {
      const place = selection.length ? document.querySelector('[role=toolbar]') : row
      place?.querySelector<HTMLElement>('[aria-label=Schedule]')?.click()
    } else if (key >= '1' && key <= '4') {
      updateTasks(tasks, () => ({ priority: Number(key) }), selection.length ? 'changed' : undefined)
    } else return false
  }
  event.preventDefault()
  return true
}
