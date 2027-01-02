// Application state, and ways to look things up in it. It holds everything the
// user can see, so that most of the app works without asking the server.

import { nameOf, plainOf } from './prose'
import { linkTo } from './references'
import { keep } from './keep'
import { isOn } from './features'
import { localDate } from './dates'
import { waitable } from './waiting'
import type { Context } from './quickadd'
import type { AuthInfo, Data, Project, Schedule, Server, Task } from './types'

/** Until we know better. */
export const SERVER: Server = { name: 'Wobbo', announcement: '', guest_links: true, theme: 'system', accent: 'green', keep_deleted_days: 30, maintenance: null }

export const store = $state<Data & { ready: boolean; auth: AuthInfo | null; today: string }>({
  ready: false,
  auth: null,
  today: localDate(),
  user: null,
  projects: [],
  sections: [],
  mentioned: [],
  waits_elsewhere: [],
  members: {},
  tasks: [],
  labels: [],
  templates: [],
  server: SERVER,
  comments: {},
  unread: [],
  doubles: [],
})

const updateToday = () => (store.today = localDate())
setInterval(updateToday, 15_000)
document.addEventListener('visibilitychange', updateToday)

// Lookups.

/** What this server is called. */
export const serverName = () => (store.user ? store.server.name : store.auth?.name) ?? 'Wobbo'

export const project = (id: string) => store.projects.find((project) => project.id === id)
export const task = (id: string | null) => (id ? store.tasks.find((task) => task.id === id) : undefined)
/** One that a text has a link to, which can be completed. */
export const mentioned = (id: string): { content: string; completed_at: number | null } | undefined => {
  const done = store.mentioned?.find((task) => task.id === id)
  return task(id) ?? (done && { ...done, completed_at: 1 })
}
export const inbox = () => store.projects.find((project) => project.is_inbox)!
export const activeProjects = () => store.projects.filter((project) => !project.archived)
/** Also those that are archived. */
export const allSectionsOf = (projectId: string) =>
  store.sections.filter((section) => section.project_id === projectId).sort((a, b) => a.position - b.position)
export const sectionsOf = (projectId: string) => allSectionsOf(projectId).filter((section) => !section.archived)
const archivedSections = $derived(new Set(store.sections.filter((section) => section.archived).map(({ id }) => id)))
/** Whether it's in an archived section. */
export const isPutAway = ({ section_id }: Pick<Task, 'section_id'>) => !!section_id && archivedSections.has(section_id)
export const membersOf = (projectId: string) => store.members[projectId] ?? []
/** Tells people apart by color. Everyone keeps the same one as long as it's free, starting with who came first. */
const personColors = $derived.by(() => {
  const ids = [...new Set(Object.values(store.members).flatMap((members) => members.map(({ id }) => id)))].sort()
  const colors = new Map<string, number>()
  const used = new Set<number>()
  for (const id of ids) {
    let color = colorOf(id)
    if (used.size === 10) used.clear()
    while (used.has(color)) color = (color + 1) % 10
    used.add(color)
    colors.set(id, color)
  }
  return colors
})
/** The end of an ID is random, the start is a timestamp. */
const colorOf = (id: string) => (parseInt(id.slice(-4), 16) || 0) % 10
export const personColor = (id: string) => personColors.get(id) ?? colorOf(id)
export const isShared = (projectId: string) => membersOf(projectId).length > 1
export const person = (projectId: string, id: string) => membersOf(projectId).find((member) => member.id === id)
// Shared by all tasks that are shown, as each of them asks for its subtasks.
const subtasks = $derived(Map.groupBy(store.tasks.filter((task) => task.parent_id).sort((a, b) => a.position - b.position), (task) => task.parent_id!))
export const subtasksOf = (id: string): Task[] => subtasks.get(id) ?? []

/** Everything below a task, parents first. */
export const descendantsOf = (id: string): Task[] => subtasksOf(id).flatMap((child) => [child, ...descendantsOf(child.id)])
/** What a task is part of, starting at the top. */
export function ancestorsOf({ parent_id }: Task): Task[] {
  const parent = task(parent_id)
  return parent ? [...ancestorsOf(parent), parent] : []
}

/** Projects that are only there to change a template, on this device. */
export const drafts = $state<{ projects: string[] }>({ projects: [] })
/** Whether it's only there to change a template, perhaps on another device. */
export const isDraft = (project: Project) => !!project.editing || drafts.projects.includes(project.id)

/** Open tasks outside of archived projects and sections, and those of a template that is being changed. */
const open = $derived.by(() => {
  const archived = new Set(store.projects.filter((project) => project.archived || isDraft(project)).map(({ id }) => id))
  return store.tasks.filter((task) => task.completed_at === null && !archived.has(task.project_id) && !isPutAway(task))
})
export const openTasks = (): readonly Task[] => open

/** Tasks that others wait for, by ID. There can be many tasks, and few that wait. */
const blockers = $derived.by(() => {
  const wanted = new Set(store.tasks.flatMap(({ waits_for }) => waits_for ?? []))
  return new Map(wanted.size ? store.tasks.filter(({ id, completed_at }) => completed_at === null && wanted.has(id)).map((task) => [task.id, task]) : [])
})
/** The open task that one waits for. It's `null` when it can't be seen, as it's in a project of others. */
export const blockerOf = ({ waits_for }: Pick<Task, 'waits_for'>): Task | null | undefined =>
  waits_for ? (blockers.get(waits_for) ?? (store.waits_elsewhere?.includes(waits_for) ? null : undefined)) : undefined
/** For `formatWait`. */
export const blockerName = (id: string) => {
  const other = blockerOf({ waits_for: id })
  return other && other.content
}
/** With a reason of its own, so not because it's part of one. */
const waits = (task: Task) => task.completed_at === null && ((task.wait_until ?? '') > store.today || blockerOf(task) !== undefined)

// The same for all lists on screen.
const waiting = $derived.by(() => {
  const found = new Set<string>()
  if (!store.tasks.some((task) => task.wait_until || task.waits_for)) return found
  const tasks = new Map(store.tasks.map((task) => [task.id, task]))
  for (const task of store.tasks) {
    for (let at: Task | undefined = task; at; at = tasks.get(at.parent_id ?? '')) if (waits(at)) found.add(task.id)
  }
  return found
})
/** Whether a task, or one that it is part of, has to wait for a day or for another task. */
export const isWaiting = ({ id }: Task) => waiting.has(id)
export const waitingTasks = () => openTasks().filter(waits)
const held = $derived.by(() => {
  const held: Record<string, Task[]> = {}
  for (const task of store.tasks) if (task.waits_for && task.completed_at === null) (held[task.waits_for] ??= []).push(task)
  return held
})
/** Open tasks that can start once another is done. */
export const waitingFor = (id: string): Task[] => held[id] ?? []
/** What can be done now. */
const available = $derived(waiting.size ? open.filter((task) => !isWaiting(task)) : open)
export const availableTasks = (): readonly Task[] => available

const labels = $derived([...new Set([...store.labels.map(({ name }) => name), ...openTasks().flatMap((task) => task.labels)])].sort((a, b) => a.localeCompare(b)))
export const allLabels = () => labels
export const labelSettings = (name: string) => store.labels.find((label) => label.name === name)
/** The name as the server stores it. */
export const cleanLabel = (name: string) => name.trim().replace(/^@+/, '').trim().replace(/\s+/g, '-')

export const byPosition = (a: Task, b: Task) => a.position - b.position || a.created_at - b.created_at
export const byPriority = (a: Task, b: Task) => a.priority - b.priority || byDate(a, b)
/** By date and time, tasks without either go last. */
export function byDate(a: Task, b: Task): number {
  const key = (task: Task) => `${task.due_date ?? '9999'} ${task.due_time ?? '99'}`
  const [first, second] = [key(a), key(b)]
  return (first < second ? -1 : first > second ? 1 : 0) || a.priority - b.priority || byPosition(a, b)
}

export const byName = (a: Task, b: Task) => a.content.localeCompare(b.content, undefined, { numeric: true }) || byPosition(a, b)
/** The newest first. */
export const byAdded = (a: Task, b: Task) => b.created_at - a.created_at || byPosition(a, b)

/** Sort tasks. Only looks at each of them once, as that takes a while when it's done for every comparison. */
export const sorted = (tasks: readonly Task[], compare: (a: Task, b: Task) => number): Task[] =>
  tasks
    .map((task) => {
      const { content, priority, due_date, due_time, wait_until, position, created_at } = task
      return { task, sort: { content: plainOf(content), priority, due_date, due_time, wait_until, position, created_at } as Task }
    })
    .sort((a, b) => compare(a.sort, b.sort))
    .map(({ task }) => task)

/** Whether a task can wait for another one. Only looked up once it's asked for. */
function canWaitFor(self: Task) {
  let can: ((other: Task) => boolean) | undefined
  return (id: string) => {
    const other = task(id)
    return !!other && (can ??= waitable(store.tasks, self))(other)
  }
}

/** What typed text can refer to, see `parse`. */
export const parseContext = (projectId: string, subtask: boolean, self?: Task, refs?: Context['refs']): Context => ({
  today: store.today,
  now: new Date().toTimeString().slice(0, 5),
  projects: subtask ? [] : activeProjects(),
  sections: subtask ? [] : store.sections.filter((section) => !section.archived),
  people: membersOf,
  tasks: () => {
    const open = new Set(openTasks())
    return store.tasks
      .filter((task) => task !== self && task.id !== self?.id && (open.has(task) || (task.project_id === projectId && task.completed_at === null)))
      .map((task) => ({ id: task.id, name: nameOf(task), project_id: task.project_id }))
  },
  refs,
  link: linkTo,
  canWait: self && canWaitFor(self),
  projectId,
  waiting: isOn(store.user?.settings, 'waiting'),
  flexible: isOn(store.user?.settings, 'chores'),
})

export const schedule = ({ due_date, due_time, recurrence }: Schedule): Schedule => ({
  due_date,
  due_time,
  recurrence,
})

/** A preference that is remembered on this device. */
export function remembered<T extends string>(key: string, fallback: T) {
  let stored: string | null = null
  try {
    stored = localStorage.getItem(key)
  } catch {
    // Some browsers don't allow it.
  }
  let value = $state((stored as T | null) ?? fallback)
  // Another tab changed it.
  addEventListener('storage', (event) => { if (event.key === key) value = (event.newValue as T | null) ?? fallback })
  return {
    get value() {
      return value
    },
    set value(next: T) {
      value = next
      keep(key, next)
    },
  }
}
