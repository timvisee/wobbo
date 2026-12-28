// Control the tasks on screen with the keyboard.

import { completeTask, deleteTask, updateTask } from './actions'
import { task as findTask } from './store.svelte'

const rows = () => [...document.querySelectorAll<HTMLElement>('main [data-task]')]
const focus = (row?: HTMLElement) => {
  row?.querySelector<HTMLElement>('[data-open]')?.focus()
  row?.scrollIntoView({ block: 'nearest' })
}

/** Handle a key, returning whether it meant something. */
export function onTaskKey(event: KeyboardEvent): boolean {
  const all = rows()
  const row = document.activeElement?.closest<HTMLElement>('[data-task]')
  const index = row ? all.indexOf(row) : -1
  const { key } = event

  if (key === 'j' || key === 'ArrowDown') focus(all[Math.min(index + 1, all.length - 1)])
  else if (key === 'k' || key === 'ArrowUp') focus(all[Math.max(index - 1, 0)])
  else {
    const task = findTask(row?.dataset.task ?? null)
    if (!row || !task) return false
    if (key === 'e' || key === 'x') {
      focus(all[index + 1] ?? all[index - 1])
      completeTask(task)
    } else if (key === 'd') row.querySelector<HTMLElement>('[aria-label=Schedule]')?.click()
    else if (key >= '1' && key <= '4') updateTask(task, { priority: Number(key) })
    else if (key === 'Delete') {
      focus(all[index + 1] ?? all[index - 1])
      deleteTask(task)
    } else return false
  }
  if (!all.length) return false
  event.preventDefault()
  return true
}
