// Application state. The server sends everything that is visible to the user in
// one go. Changes are applied locally right away and then sent to the server,
// after which the state is loaded again to pick up its side effects.

import { api, ApiError } from './api'
import { formatDate, localDate } from './dates'
import type { AuthInfo, Member, Project, Schedule, Section, Task, User } from './types'

interface Data {
  user: User | null
  projects: Project[]
  sections: Section[]
  members: Record<string, Member[]>
  tasks: Task[]
}

export const store = $state<Data & { ready: boolean; auth: AuthInfo | null; today: string }>({
  ready: false,
  auth: null,
  today: localDate(),
  user: null,
  projects: [],
  sections: [],
  members: {},
  tasks: [],
})

// Loading.

let pending = 0
let dragging = false
let stale = false
let generation = 0
let timer: ReturnType<typeof setTimeout> | undefined

/** Load everything from the server. */
export async function refresh() {
  // A response from before a local change would undo it on screen, so wait.
  if (pending || dragging) {
    stale = true
    return
  }
  stale = false
  const started = ++generation
  try {
    const data = await api<Data>('GET', '/state')
    if (pending || dragging) stale = true
    else if (started === generation) Object.assign(store, data)
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) await signedOut()
    else if (!store.ready) throw error
  }
}

function refreshSoon() {
  clearTimeout(timer)
  timer = setTimeout(refresh, 100)
}

export function setDragging(value: boolean) {
  dragging = value
  if (!value && stale) refreshSoon()
}

async function signedOut() {
  events?.close()
  events = undefined
  Object.assign(store, { user: null, projects: [], sections: [], members: {}, tasks: [] })
  store.auth = await api<AuthInfo>('GET', '/auth')
}

let events: EventSource | undefined

function listen() {
  events?.close()
  events = new EventSource('/api/events')
  // Also fires after reconnecting, when changes may have been missed.
  events.onopen = refreshSoon
  events.onmessage = refreshSoon
}

/** Start the app, or restart it after signing in or out. */
export async function start() {
  await refresh()
  if (store.user) listen()
  store.ready = true
}

setInterval(() => (store.today = localDate()), 15_000)
document.addEventListener('visibilitychange', () => {
  store.today = localDate()
  if (!document.hidden && store.user) refreshSoon()
})

// Notifications.

interface Toast {
  id: number
  text: string
  error: boolean
  undo?: () => void
}

export const toasts = $state<Toast[]>([])
let lastToast = 0

export function toast(text: string, options: { error?: boolean; undo?: () => void } = {}) {
  const id = ++lastToast
  // Keep a few at most, so they never cover the page.
  toasts.splice(0, toasts.length - 2)
  toasts.push({ id, text, error: options.error ?? false, undo: options.undo })
  setTimeout(() => dismiss(id), options.undo ? 8000 : 5000)
}

export function dismiss(id: number) {
  const index = toasts.findIndex((toast) => toast.id === id)
  if (index >= 0) toasts.splice(index, 1)
}

export const showError = (error: unknown) => toast((error as Error).message, { error: true })

// Changes.

/**
 * Make a change on the server, optionally applying it locally up front.
 * Resolves to undefined after showing a message when it fails.
 */
export async function change<T = void>(
  method: string,
  path: string,
  body?: unknown,
  optimistic?: () => void,
): Promise<T | undefined> {
  optimistic?.()
  pending++
  let result: T | undefined
  try {
    result = (await api<T>(method, path, body)) ?? (true as T)
  } catch (error) {
    showError(error)
  } finally {
    pending--
  }
  await refresh()
  return result
}

export type TaskInput = Partial<
  Omit<Task, 'id' | 'created_by' | 'position' | 'completed_at' | 'created_at' | 'comment_count'>
>

export const addTask = (input: TaskInput) => change<Task>('POST', '/tasks', input)

export const updateTask = (task: Task, input: TaskInput) =>
  change('PATCH', `/tasks/${task.id}`, input, () => {
    const local = store.tasks.find(({ id }) => id === task.id)
    if (local) Object.assign(local, input)
  })

export async function deleteTask(task: Task) {
  const done = await change('DELETE', `/tasks/${task.id}`, undefined, () => {
    store.tasks = store.tasks.filter(({ id, parent_id }) => id !== task.id && parent_id !== task.id)
  })
  if (done) toast('Task deleted')
}

export async function completeTask(task: Task) {
  const { due_date, recurrence } = task
  const done = await change('POST', `/tasks/${task.id}/complete`, { today: store.today }, () => {
    if (recurrence) return
    if (task.parent_id) {
      const local = store.tasks.find(({ id }) => id === task.id)
      if (local) local.completed_at = Date.now()
    } else {
      store.tasks = store.tasks.filter(({ id, parent_id }) => id !== task.id && parent_id !== task.id)
    }
  })
  if (!done) return
  if (recurrence) {
    const next = store.tasks.find(({ id }) => id === task.id)?.due_date
    toast(next ? `Done, next up ${formatDate(next, store.today)}` : 'Done', {
      undo: () => change('PATCH', `/tasks/${task.id}`, { due_date }),
    })
  } else {
    toast('Task completed', { undo: () => reopenTask(task.id) })
  }
}

export const reopenTask = (id: string) =>
  change('POST', `/tasks/${id}/reopen`, undefined, () => {
    const local = store.tasks.find((task) => task.id === id)
    if (local) local.completed_at = null
  })

/** Put tasks in a new order, moving them to a section if one is given. */
export const reorderTasks = (ids: string[], target?: { project_id: string; section_id: string | null }) =>
  change('POST', '/tasks/reorder', { ids, ...target }, () => {
    const byId = new Map(store.tasks.map((task) => [task.id, task]))
    ids.forEach((id, position) => {
      const task = byId.get(id)
      if (task) Object.assign(task, { position, ...target })
    })
  })

// Lookups.

export const project = (id: string) => store.projects.find((project) => project.id === id)
export const inbox = () => store.projects.find((project) => project.is_inbox)!
export const activeProjects = () => store.projects.filter((project) => !project.archived)
export const sectionsOf = (projectId: string) =>
  store.sections.filter((section) => section.project_id === projectId).sort((a, b) => a.position - b.position)
export const membersOf = (projectId: string) => store.members[projectId] ?? []
export const isShared = (projectId: string) => membersOf(projectId).length > 1
export const person = (projectId: string, id: string) => membersOf(projectId).find((member) => member.id === id)
export const subtasksOf = (id: string) =>
  store.tasks.filter((task) => task.parent_id === id).sort((a, b) => a.position - b.position)

/** Open tasks outside of archived projects. */
export function openTasks(): Task[] {
  const archived = new Set(store.projects.filter((project) => project.archived).map(({ id }) => id))
  return store.tasks.filter((task) => task.completed_at === null && !archived.has(task.project_id))
}

export const allLabels = () =>
  [...new Set(openTasks().flatMap((task) => task.labels))].sort((a, b) => a.localeCompare(b))

export const byPosition = (a: Task, b: Task) => a.position - b.position || a.created_at - b.created_at
export const byPriority = (a: Task, b: Task) => a.priority - b.priority || byDate(a, b)
/** By date and time, tasks without either go last. */
export function byDate(a: Task, b: Task): number {
  const key = (task: Task) => `${task.due_date ?? '9999'} ${task.due_time ?? '99'}`
  return key(a).localeCompare(key(b)) || a.priority - b.priority || byPosition(a, b)
}

export const schedule = ({ due_date, due_time, recurrence }: Schedule): Schedule => ({
  due_date,
  due_time,
  recurrence,
})

/** A preference that is remembered on this device. */
export function remembered<T extends string>(key: string, fallback: T) {
  let value = $state((localStorage.getItem(key) as T | null) ?? fallback)
  return {
    get value() {
      return value
    },
    set value(next: T) {
      value = next
      localStorage.setItem(key, next)
    },
  }
}
