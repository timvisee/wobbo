// How to show tasks on a page: in which order and in which groups.

import { isOverdue } from './chores'
import { addDays } from './dates'
import type { Member, Project, Task } from './types'

export const SORTS = { manual: 'Manual', date: 'Date', priority: 'Priority', name: 'Name', added: 'Newest first', wait: 'Back first' }
export const GROUPS = { section: 'Section', none: 'Nothing', date: 'Date', priority: 'Priority', person: 'Person', label: 'Label', project: 'Project' }
export type Sort = keyof typeof SORTS
export type Group = keyof typeof GROUPS

export interface View {
  sort: Sort
  group: Group
  /** Show tasks that wait too. */
  waiting: boolean
  completed: boolean
  /** Show tasks that are assigned to someone else, on pages about what to do when. */
  others: boolean
}

/** Without changes by the user. The first options are the usual ones. */
export const PAGES = {
  project: { view: { sort: 'manual', group: 'section', waiting: false, completed: false, others: true }, sorts: ['manual', 'date', 'priority', 'name', 'added'], groups: ['section', 'none', 'date', 'priority', 'person', 'label'] },
  today: { view: { sort: 'date', group: 'date', waiting: false, completed: false, others: false }, sorts: ['date', 'priority', 'name', 'added'], groups: ['date', 'none', 'priority', 'project', 'label'] },
  upcoming: { view: { sort: 'date', group: 'date', waiting: false, completed: false, others: false }, sorts: ['date', 'priority', 'name', 'added'], groups: [] },
  assigned: { view: { sort: 'date', group: 'none', waiting: false, completed: false, others: true }, sorts: ['date', 'priority', 'name', 'added'], groups: ['none', 'date', 'priority', 'project', 'label'] },
  waiting: { view: { sort: 'wait', group: 'none', waiting: true, completed: false, others: true }, sorts: ['wait', 'date', 'priority', 'name', 'added'], groups: ['none', 'date', 'priority', 'project', 'label'] },
  label: { view: { sort: 'date', group: 'none', waiting: false, completed: false, others: true }, sorts: ['date', 'priority', 'name', 'added'], groups: ['none', 'date', 'priority', 'project'] },
} satisfies Record<string, { view: View; sorts: Sort[]; groups: Group[] }>
export type Page = keyof typeof PAGES

/** Fill in what the user didn't change. Skips options that don't exist here, or not anymore. */
export function complete(page: Page, changes: Partial<View> = {}): View {
  const { view, sorts, groups } = PAGES[page] as { view: View; sorts: Sort[]; groups: Group[] }
  return {
    sort: sorts.includes(changes.sort!) ? changes.sort! : view.sort,
    group: groups.includes(changes.group!) ? changes.group! : view.group,
    waiting: changes.waiting ?? view.waiting,
    completed: changes.completed ?? view.completed,
    others: changes.others ?? view.others,
  }
}

/** Whether it's up to someone else. Without anyone assigned it's for everyone, so for this person too. */
export const isForOther = ({ assignee_id }: Pick<Task, 'assignee_id'>, me?: string) => !!assignee_id && assignee_id !== me

/** What differs from the default, which is all that is stored. */
export function changesOf(page: Page, view: View): Partial<View> {
  const { view: usual } = PAGES[page]
  return Object.fromEntries(Object.entries(view).filter(([key, value]) => value !== usual[key as keyof View]))
}

export interface TaskGroup {
  key: string
  title: string
  tasks: Task[]
  /** What tasks in this group have in common, to add or move one there. */
  input?: Partial<Pick<Task, 'due_date' | 'priority' | 'assignee_id'>>
}

interface Names {
  today: string
  people: Member[]
  projects: Pick<Project, 'id' | 'name'>[]
  priorities: string[]
}

/** Split up tasks. Groups without any are left out, unless `all` that can be moved to are needed. */
export function groupTasks(tasks: Task[], by: Group, { today, people, projects, priorities }: Names, all = false): TaskGroup[] {
  let groups: TaskGroup[]
  const group = (key: string, title: string, includes: (task: Task) => boolean, input?: TaskGroup['input']): TaskGroup =>
    ({ key, title, tasks: tasks.filter(includes), input })
  if (by === 'date') {
    const tomorrow = addDays(today, 1)
    const week = addDays(today, 7)
    groups = [
      group('overdue', 'Overdue', (task) => isOverdue(task, today)),
      // Including flexible ones that could have been done before.
      group('today', 'Today', (task) => !!task.due_date && task.due_date <= today && !isOverdue(task, today), { due_date: today }),
      group('tomorrow', 'Tomorrow', ({ due_date }) => due_date === tomorrow, { due_date: tomorrow }),
      group('week', 'Next 7 days', ({ due_date }) => !!due_date && due_date > tomorrow && due_date <= week),
      group('later', 'Later', ({ due_date }) => !!due_date && due_date > week),
      group('none', 'No date', ({ due_date }) => !due_date, { due_date: null }),
    ]
  } else if (by === 'priority') {
    groups = [1, 2, 3, 4].map((priority) => group(`${priority}`, priorities[priority], (task) => task.priority === priority, { priority }))
  } else if (by === 'person') {
    groups = [
      ...people.map(({ id, name }) => group(id, name, (task) => task.assignee_id === id, { assignee_id: id })),
      group('none', 'Nobody', ({ assignee_id }) => !assignee_id, { assignee_id: null }),
    ]
  } else if (by === 'label') {
    const labels = [...new Set(tasks.flatMap((task) => task.labels))].sort((a, b) => a.localeCompare(b))
    groups = [...labels.map((label) => group(`@${label}`, `@${label}`, (task) => task.labels.includes(label))), group('none', 'No label', (task) => !task.labels.length)]
  } else if (by === 'project') {
    groups = projects.map(({ id, name }) => group(id, name, (task) => task.project_id === id))
  } else {
    return [group('all', '', () => true)]
  }
  return groups.filter(({ tasks, input }) => tasks.length || (all && input))
}
