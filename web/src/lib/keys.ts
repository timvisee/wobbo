// Control the tasks on screen with the keyboard.

import { tick } from 'svelte'
import { completeTasks, deleteTasks, reorderTasks, updateTasks } from './actions'
import { clearSelection, completedRows, isChoosing, selectCompletedRange, selectRange, selectedCompleted, selectedTasks, taskOfRow, taskRows, toggleCompleted, toggleSelected } from './selection.svelte'
import { isLost, toContent } from './focus'
import { announce } from './toasts.svelte'
import { subtasksOf, task as findTask } from './store.svelte'

/** The last task that had the focus, to continue there when it goes away. */
let last: { id: string; index: number; path: string } | undefined
if (typeof document !== 'undefined')
  document.addEventListener('focusin', ({ target }) => {
    const element = target as Element
    if (element.matches('main')) return
    const row = element.closest<HTMLElement>('main [data-task]')
    if (row) last = { id: row.dataset.task!, index: taskRows().indexOf(row), path: location.pathname }
    // Dialogs and the selection bar are about the same task.
    else if (element.closest('main') && !element.closest('[role=toolbar]')) last = undefined
  })

const focus = (row?: HTMLElement) => {
  row?.querySelector<HTMLElement>('[data-open]')?.focus()
  row?.scrollIntoView({ block: 'nearest' })
}

/** Continue at the same task, or the one that took its place, after what had the focus went away. */
export async function resume() {
  await tick()
  if (!isLost()) return
  const all = taskRows()
  const row = last && (all.find((row) => row.dataset.task === last!.id) ?? all[Math.min(last.index, all.length - 1)])
  if (row) row.querySelector<HTMLElement>('[data-open]')?.focus({ preventScroll: true })
  else toContent()
}

/** Whether the last thing that someone used was the keyboard. */
let byKeyboard = false
if (typeof document !== 'undefined') {
  document.addEventListener('keydown', () => (byKeyboard = true), true)
  document.addEventListener('pointerdown', () => (byKeyboard = false), true)
}
/** The same, after what may have been clicked instead. */
export async function resumeKeys() {
  if (byKeyboard) await resume()
}

const announceSelection = () => announce(`${selectedTasks().length} selected`)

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
    announce(`Moved to ${to + 1} of ${ids.length}`)
  } else announce(by < 0 ? 'Already at the top' : 'Already at the bottom')
  // Moving it takes the focus away.
  const page = row.closest('dialog, main')
  tick().then(() => focus(page?.querySelector<HTMLElement>(`[data-task="${CSS.escape(task.id)}"]`) ?? undefined))
  return true
}

/** Subtasks can be moved in the details of a task too. */
export function onDialogKey(event: KeyboardEvent) {
  const row = (event.target as Element).closest<HTMLElement>('dialog [data-task]')
  const by = { ArrowUp: -1, ArrowDown: 1 }[event.key]
  if (row && by && event.altKey && !(event.target as Element).closest('[popover]') && moveTask(row, by)) event.preventDefault()
}

/** Completed tasks can be selected and deleted. */
function onCompletedKey(event: KeyboardEvent): boolean {
  const all = completedRows()
  const row = document.activeElement?.closest<HTMLElement>('main [data-completed]') ?? undefined
  const selection = selectedCompleted()
  const { key } = event
  if (event.altKey || (!row && !selection.length && !isChoosing() && (!all.length || taskRows().length))) return false

  const index = row ? all.indexOf(row) : -1
  const by = key === 'j' || key === 'ArrowDown' ? 1 : key === 'k' || key === 'ArrowUp' ? -1 : 0
  const announceCompleted = () => announce(`${selectedCompleted().length} selected`)
  if (by) {
    // Back to the open tasks above these.
    if (!all.length || (index === 0 && by < 0 && !event.shiftKey)) return false
    const next = all[Math.max(0, Math.min(index + by, all.length - 1))]
    if (event.shiftKey) {
      selectCompletedRange(next.dataset.completed!, { from: row?.dataset.completed })
      announceCompleted()
    }
    focus(next)
  } else if (key === 'Escape') {
    if (!selection.length && !isChoosing()) return false
    clearSelection()
  } else {
    const task = row && taskOfRow(row)
    if (key === 's' && task) {
      toggleCompleted(task)
      announceCompleted()
    } else if (key === 'Delete' && (selection.length || task)) {
      const tasks = selection.length ? selection : [task!]
      const ids = new Set(tasks.map(({ id }) => id))
      const stays = (row: HTMLElement) => !ids.has(row.dataset.completed!)
      focus(all.slice(index + 1).find(stays) ?? all.slice(0, Math.max(index, 0)).findLast(stays))
      deleteTasks(tasks)
      clearSelection()
    } else return false
  }
  event.preventDefault()
  return true
}

/** Handle a key, returning whether it meant something. */
export function onTaskKey(event: KeyboardEvent): boolean {
  if (!selectedTasks().length && onCompletedKey(event)) return true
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
    if (event.shiftKey) {
      selectRange(next.dataset.task!, { from: row?.dataset.task })
      announceSelection()
    }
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
    if (key === 's' && task) {
      toggleSelected(task.id)
      announceSelection()
    } else if (key === 'e' || key === 'x') remove(() => completeTasks(tasks))
    else if (key === 'Delete') remove(() => deleteTasks(tasks))
    else if (key === 'd') {
      const place = selection.length ? document.querySelector('[role=toolbar]') : row
      place?.querySelector<HTMLElement>('button[aria-label=Date]')?.click()
    } else if (key >= '1' && key <= '4') {
      updateTasks(tasks, () => ({ priority: Number(key) }), selection.length ? 'changed' : undefined)
    } else return false
  }
  event.preventDefault()
  return true
}
