// Reads and changes how the user wants to see pages, on all of their devices.

import { updateProject } from './actions'
import { settings, updateSettings } from './settings.svelte'
import { byAdded, byDate, byName, byPosition, byPriority, membersOf, sorted, store } from './store.svelte'
import { PRIORITY_NAMES } from './theme.svelte'
import type { Project, Task } from './types'
import { changesOf, complete, groupTasks, isForOther, type Page, type View } from './views'

export const COMPARE = {
  manual: byPosition, date: byDate, priority: byPriority, name: byName, added: byAdded,
  /** What only waits for another task could be back any time, so that is last. */
  wait: (a: Task, b: Task) => (a.wait_until ?? '9').localeCompare(b.wait_until ?? '9') || byDate(a, b),
}

export const viewOf = (page: Page, project?: Project): View =>
  complete(page, project ? project.view : settings().views?.[page])

export function changeView(page: Page, changes: Partial<View>, project?: Project) {
  const view = changesOf(page, { ...viewOf(page, project), ...changes })
  if (project) updateProject(project, { view })
  else updateSettings({ views: { ...settings().views, [page]: view } })
}

/** Tasks for a page that can leave out those of others. */
export const forPage = (page: 'today' | 'upcoming', tasks: readonly Task[]): readonly Task[] =>
  viewOf(page).others ? tasks : tasks.filter((task) => !isForOther(task, store.user?.id))

export const groupsOf = (tasks: Task[], { sort, group }: View, { project, all }: { project?: Project; all?: boolean } = {}) =>
  groupTasks(sorted(tasks, COMPARE[sort]), group, {
    today: store.today, people: project ? membersOf(project.id) : [], projects: store.projects, priorities: [...PRIORITY_NAMES.slice(0, 4), 'No priority'],
  }, all)
