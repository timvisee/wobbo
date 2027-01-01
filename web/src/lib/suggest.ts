// Which other tasks to suggest while typing.
import { nameOf } from './prose'
import { fold } from './fold'
import { byPosition, openTasks, store, task as findTask } from './store.svelte'
import type { Task } from './types'
import { candidates } from './waiting'

const matching = (tasks: readonly Task[], text: string) => {
  const words = fold(text).split(/\s+/).filter(Boolean)
  return tasks.filter((task) => { const name = fold(nameOf(task)); return words.every((word) => name.includes(word)) })
}

/** Tasks to refer to, starting with those in the same project. */
export const suggestTasks = (text: string, projectId: string, self?: string) =>
  matching(openTasks(), text)
    .filter(({ id }) => id !== self)
    .sort((a, b) => Number(b.project_id === projectId) - Number(a.project_id === projectId) || byPosition(a, b))
    .slice(0, 20)

/** Tasks that one can wait for. A new one doesn't have an ID yet. */
export const suggestWaits = (text: string, projectId: string, self?: string, parent?: string | null) =>
  matching(candidates(store.tasks, findTask(self ?? null) ?? ({ id: '', project_id: projectId, parent_id: parent ?? null } as Task)), text)
    .sort(byPosition)
    .slice(0, 20)
