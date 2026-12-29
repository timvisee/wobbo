// Control the tasks on screen with the keyboard.

import { tick } from 'svelte'
import { completeTasks, deleteTasks, reorderTasks, updateTasks } from './actions'
import { clearSelection, selectRange, selectedTasks, taskRows } from './selection.svelte'
import { subtasksOf, task as findTask } from './store.svelte'

/** The last task that had the focus, to continue there when it goes away. */
let last: { id: string; index: number; path: string } | undefined
if (typeof document !== 'undefined')
  document.addEventListener('focusin', ({ target }) => {
    const element = target as Element
    const row = element.closest<HTMLElement>('main [data-task]')
    if (row) last = { id: row.dataset.task!, index: taskRows().indexOf(row), path: location.pathname }
    // Dialogs and the selection bar are about the same task.
    else if (element.closest('main') && !element.closest('[role=toolbar]')) last = undefined
  })

const focus = (row?: HTMLElement) => {
  row?.querySelector<HTMLElement>('[data-open]')?.focus()
  row?.scrollIntoView({ block: 'nearest' })
}

/** Move a task up or down in its list, if that has an order of its own. */
export function moveTask(row: HTMLElement, by: number): boolean {
  const task = findTask(row.dataset.task!)
  if (!task || !by) return false
  let ids: string[]
  const list = row.closest('[data-ordered]')
  if (task.parent_id && row.parentElement?.parentElement?.classList.contains('children')) {
    ids = subtasksOf(task.parent_id).map(({ id }) => id)
  } else {
    if (!list) return false
    ids = [...list.querySelectorAll<HTMLElement>(':scope > .item > .collapse > [data-task]')].map((row) => row.dataset.task!)
  }
  const index = ids.indexOf(task.id)
  const to = index + by
  if (to >= 0 && to < ids.length) {
    ids.splice(to, 0, ...ids.splice(index, 1))
    reorderTasks(ids)
  }
  // Moving it takes the focus away.
  tick().then(() => focus(taskRows().find((row) => row.dataset.task === task.id)))
  return true
}

/** Handle a key, returning whether it meant something. */
export function onTaskKey(event: KeyboardEvent): boolean {
  const all = taskRows()
  const row = document.activeElement?.closest<HTMLElement>('main [data-task]') ?? undefined
  const index = row ? all.indexOf(row) : -1
  const { key } = event
  const selection = selectedTasks()

  if (event.altKey) {
    if (!row || !moveTask(row, key === 'ArrowUp' ? -1 : key === 'ArrowDown' ? 1 : 0)) return false
    event.preventDefault()
    return true
  }

  const down = key === 'j' || key === 'ArrowDown'
  if (down || key === 'k' || key === 'ArrowUp') {
    if (!all.length) return false
    let to = index + (down ? 1 : -1)
    if (!row && last?.path === location.pathname) {
      const same = all.findIndex((row) => row.dataset.task === last!.id)
      // The next one took its place.
      if (same < 0) to = down ? last.index : last.index - 1
      else to = same + (down ? 1 : -1)
    }
    const next = all[Math.max(0, Math.min(to, all.length - 1))]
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
