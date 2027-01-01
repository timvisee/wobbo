// Which other tasks to suggest while typing. There can be tens of thousands, and this runs at every letter.
import { nameOf } from './prose'
import { fold } from './fold'
import { byPosition, openTasks, store, task as findTask } from './store.svelte'
import type { Task } from './types'
import { waitable } from './waiting'

/** Nobody looks through more than this, and drawing them takes long. */
const MOST = 100

/** Names to compare with, by the text that they are from. */
const folded = new Map<string, string>()
function nameToFind(task: Task): string {
  const { content } = task
  let name = folded.get(content)
  if (name === undefined) {
    if (folded.size > 100_000) folded.clear()
    folded.set(content, (name = fold(nameOf(task))))
  }
  return name
}

export interface Suggested {
  tasks: Task[]
  /** How many were left out. */
  more: number
}

/** First those in the same project, and then those that start with the text. */
export function search(tasks: readonly Task[], text: string, projectId: string): Suggested {
  const whole = fold(text).trim()
  const words = whole.split(/\s+/).filter(Boolean)
  const groups: [Task[], Task[], Task[], Task[]] = [[], [], [], []]
  for (const task of tasks) {
    const name = nameToFind(task)
    if (words.every((word) => name.includes(word))) groups[(task.project_id === projectId ? 0 : 2) + (name.startsWith(whole) ? 0 : 1)].push(task)
  }
  const found: Task[] = []
  for (const group of groups) {
    if (found.length >= MOST) break
    for (const task of group.sort(byPosition).slice(0, MOST - found.length)) found.push(task)
  }
  return { tasks: found, more: groups.reduce((sum, { length }) => sum + length, 0) - found.length }
}

/** Tasks to refer to. */
export const suggestTasks = (text: string, projectId: string, self?: string): Suggested =>
  search(openTasks().filter(({ id }) => id !== self), text, projectId)

/**
 * Tasks that one can wait for. A new one doesn't have an ID yet. Keep these while typing, as going
 * through all of them takes longer than `search`.
 */
export function waitOptions(projectId: string, self?: string | null, parent?: string | null): Task[] {
  const task = findTask(self ?? null) ?? ({ id: '', project_id: projectId, parent_id: parent ?? null } as Task)
  const can = waitable(store.tasks, task)
  // Those of an archived project only within that.
  const open = new Set(openTasks())
  return store.tasks.filter((other) => (open.has(other) || other.project_id === projectId) && can(other))
}
