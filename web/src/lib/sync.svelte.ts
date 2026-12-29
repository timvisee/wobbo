// Keeps the state in sync with the server.
//
// Changes are applied to the local state right away and put in a queue, which is
// stored in the browser. The queue is sent to the server in order, whenever it
// can be reached. Once it is empty, the state is loaded from the server again to
// pick up changes by others. The server handles changes that are sent twice.

import { ApiError, api, isUnreachable } from './api'
import { addChanges, clearData, loadChanges, loadData, loadValue, recoverChanges, removeChange, saveData, saveValue, type Change } from './local'
import { store } from './store.svelte'
import { showError, toast } from './toasts.svelte'
import type { AuthInfo, Comment, Data } from './types'

const RETRY_MS = 5000

export const connection = $state({
  online: true,
  /** Number of changes that were not sent yet. */
  waiting: 0,
})

/** Changes that are being stored. */
let saving = 0
/** Increases with every local change, to recognize outdated responses. */
let revision = 0
let dragging = false
let failures = 0
let events: EventSource | undefined

const EMPTY: Data = { user: null, projects: [], sections: [], members: {}, tasks: [], labels: [], comments: {} }

function localData(): Data {
  const { user, projects, sections, members, tasks, labels, comments } = store
  return $state.snapshot({ user, projects, sections, members, tasks, labels, comments }) as Data
}

export interface Step {
  method: string
  path: string
  body?: unknown
  /** Makes the same change to the local state. */
  apply: () => void
  /** To mention when it fails. */
  name?: string
}

/** Make a change, now and on the server once possible. */
export const change = (method: string, path: string, body: unknown, apply: () => void, name?: string) =>
  changeAll([{ method, path, body, apply, name }])

/** Make several changes at once, which is a lot faster than one by one. */
export function changeAll(steps: Step[]) {
  if (!steps.length) return
  revision++
  for (const { apply } of steps) apply()
  connection.waiting += steps.length
  saving += steps.length
  const user = store.user!.id
  const entries: Change[] = steps.map(({ method, path, body, name }) => ({ user, method, path, body: $state.snapshot(body), name }))
  addChanges(entries, localData())
    .then(() => tabs.postMessage('changed'))
    .catch(async () => {
      // No storage, such as in some private windows. Still works while online.
      for (const { method, path, body } of entries) {
        try {
          await api(method, path, body)
        } catch (error) {
          showError(error)
        }
      }
    })
    .finally(() => {
      saving -= steps.length
      synchronize()
    })
  // Ask the browser not to clean up, now that it holds something of value.
  if (!connection.online) navigator.storage?.persist?.()
}

/**
 * Do something that needs a connection. Resolves to undefined after showing a
 * message when it fails.
 */
export async function request<T = true>(method: string, path: string, body?: unknown): Promise<T | undefined> {
  // It may build on earlier changes.
  await synchronize()
  try {
    if (connection.waiting) throw new ApiError("This isn't possible while offline", 0)
    const result = await api<T>(method, path, body)
    await synchronize()
    return result ?? (true as T)
  } catch (error) {
    if (isUnreachable(error)) {
      disconnected()
      toast("This isn't possible while offline", { error: true })
    } else {
      showError(error)
    }
  }
}

/** Load something that isn't part of the state, or what it was last time. */
export async function load<T>(path: string): Promise<T | undefined> {
  try {
    const result = await api<T>('GET', path)
    saveValue(path, result).catch(() => {})
    return result
  } catch (error) {
    if (!isUnreachable(error)) throw error
    disconnected()
    return loadValue<T>(path).catch(() => undefined)
  }
}

// Synchronizing.

let running: Promise<void> | undefined
let again = false

/** Send changes and load the latest state. */
export function synchronize(): Promise<void> {
  again = true
  running ??= synchronizeUntilDone()
  return running
}

async function synchronizeUntilDone() {
  // Never finish before `running` is assigned.
  await null
  try {
    while (again && store.user) {
      again = false
      await exclusively(sendChanges)
      if (store.user) await loadState()
    }
  } catch (error) {
    showError(error)
  } finally {
    running = undefined
  }
}

let soon: ReturnType<typeof setTimeout> | undefined
function synchronizeSoon() {
  clearTimeout(soon)
  soon = setTimeout(synchronize, 100)
}

/** Only let one tab send changes. Locks don't exist on plain HTTP. */
const exclusively = (run: () => Promise<void>): Promise<void> =>
  navigator.locks ? navigator.locks.request('wobbo', () => run()).then(() => {}) : run()

async function sendChanges() {
  const user = store.user!.id
  const changes = await loadChanges(user).catch(() => [])
  let sent = 0
  for (const change of changes) {
    if (!(await send(change))) break
    await removeChange(change.id!)
    sent++
  }
  connection.waiting = changes.length - sent + saving
  if (sent) tabs.postMessage('changed')
}

/** Send a change. Returns whether it is dealt with. */
async function send(change: Change): Promise<boolean> {
  try {
    await api(change.method, change.path, change.body, change.user)
  } catch (error) {
    const { status, message } = error as ApiError
    if (status === 0) {
      disconnected()
      return false
    }
    if (status === 401) {
      await signedOut()
      return false
    }
    // Could be temporary, but don't hold up the rest forever.
    if (status >= 500 && ++failures < 3) {
      retry()
      return false
    }
    // Deleting what is gone already is fine.
    if (!(status === 404 && change.method === 'DELETE') && !(await rescue(change))) {
      const reason = status === 404 ? 'it no longer exists' : message
      toast(`Couldn't save ${change.name ? `“${change.name}”` : 'a change'}: ${reason}`, { error: true })
    }
  }
  failures = 0
  connected()
  return true
}

/** Keep a new task when the place it was meant for is gone. */
async function rescue({ method, path, body, user }: Change): Promise<boolean> {
  if (method !== 'POST' || path !== '/tasks') return false
  const { project_id, section_id, parent_id, assignee_id, ...rest } = body as Record<string, unknown>
  try {
    await api(method, path, rest, user)
  } catch {
    return false
  }
  toast(`“${rest.content}” was added to your inbox, because its project or section is gone`)
  return true
}

async function loadState() {
  // The server doesn't know about these changes yet.
  if (connection.waiting || dragging) return
  const started = revision
  let data: Omit<Data, 'comments'>
  try {
    data = await api('GET', '/state')
  } catch (error) {
    if ((error as ApiError).status === 401) await signedOut()
    else if (isUnreachable(error)) disconnected()
    else showError(error)
    return
  }
  connected()
  // Another tab may have made changes in the meantime.
  const others = await loadChanges(data.user!.id).catch(() => [])
  if (started !== revision || dragging || others.length) return
  Object.assign(store, data)
  await saveData(localData()).catch(() => {})
  loadMissingComments()
}

export function setDragging(value: boolean) {
  dragging = value
  if (!value) synchronizeSoon()
}

/** Load the comments of a task, unless there are local changes. */
export async function loadComments(taskId: string) {
  if (connection.waiting) return
  const started = revision
  try {
    const comments = await api<Comment[]>('GET', `/tasks/${taskId}/comments`)
    if (started !== revision) return
    store.comments[taskId] = comments
    await saveData(localData())
  } catch (error) {
    if (isUnreachable(error)) disconnected()
  }
}

let loadingComments = false
/** Have all comments at hand, for when the connection goes away. */
async function loadMissingComments() {
  if (loadingComments) return
  loadingComments = true
  try {
    await loadCommentsThatChanged()
  } finally {
    loadingComments = false
  }
}

async function loadCommentsThatChanged() {
  const counts = new Map(store.tasks.map((task) => [task.id, task.comment_count]))
  for (const id of Object.keys(store.comments)) if (!counts.has(id)) delete store.comments[id]
  for (const [id, count] of counts) {
    if (!connection.online) break
    if (count !== (store.comments[id]?.length ?? 0)) await loadComments(id)
  }
}

// Connection.

let retryTimer: ReturnType<typeof setTimeout> | undefined
/** Check again in a while. */
function retry() {
  // Keep an earlier one. Browsers reconnect to events more often than this, and
  // would postpone it forever.
  retryTimer ??= setTimeout(() => {
    retryTimer = undefined
    synchronize()
  }, RETRY_MS)
}

function disconnected() {
  connection.online = false
  retry()
}

function connected() {
  connection.online = true
  if (!events) listen()
}

function listen() {
  const source = new EventSource('/api/events')
  events = source
  // Also fires after reconnecting, when messages may have been missed.
  let opened = false
  source.onopen = () => {
    opened = true
    synchronizeSoon()
  }
  source.onmessage = synchronizeSoon
  source.onerror = () => {
    // Browsers don't reconnect after every kind of error.
    if (source.readyState === EventSource.CLOSED && events === source) events = undefined
    // Losing the connection is a hint to check right away. When it never works,
    // because a proxy gets in the way, this checks for changes now and then.
    if (opened) synchronizeSoon()
    else retry()
    opened = false
  }
}

addEventListener('online', synchronizeSoon)
addEventListener('offline', disconnected)
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) synchronizeSoon()
})

// Other tabs share the stored data. They get a message when it changed.
const tabs = new BroadcastChannel('wobbo')
tabs.onmessage = async () => {
  const started = revision
  const data = await loadData().catch(() => undefined)
  if (!store.user || dragging || saving || started !== revision) return
  if (data?.user?.id === store.user.id) {
    Object.assign(store, data)
    connection.waiting = (await loadChanges(data.user.id)).length + saving
  } else {
    synchronizeSoon()
  }
}

// Starting.

/** Start the app, or start over after signing in. */
export async function start() {
  await recoverChanges().catch(() => {})
  const data = await loadData().catch(() => undefined)
  if (data?.user) {
    // Show what we have right away, the rest can follow. An older version may
    // have stored less.
    Object.assign(store, EMPTY, data)
  } else {
    try {
      Object.assign(store, EMPTY, await api<Data>('GET', '/state'))
      await saveData(localData()).catch(() => {})
    } catch (error) {
      if ((error as ApiError).status !== 401) throw error
      store.auth = await api<AuthInfo>('GET', '/auth')
      Object.assign(store, EMPTY)
    }
  }
  if (store.user) {
    connection.waiting = (await loadChanges(store.user.id).catch(() => [])).length + saving
    synchronizeSoon()
  }
  store.ready = true
}

/** The session ended. Changes that were not sent stay until the next one. */
async function signedOut() {
  events?.close()
  events = undefined
  await clearData().catch(() => {})
  tabs.postMessage('changed')
  await start()
}
