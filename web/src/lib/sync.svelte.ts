// Keeps the state in sync with the server.
//
// Changes are applied to the local state right away and put in a queue, which is
// stored in the browser. The queue is sent to the server in order, whenever it
// can be reached. Once it is empty, the state is loaded from the server again to
// pick up changes by others. The server handles changes that are sent twice.

import { plainOf } from './prose'
import { keep } from './keep'
import { forgetDrafts } from './drafts'
import { ApiError, api, apiChanged, isUnreachable } from './api'
import { addChanges, atRisk, clearData, isUsable, loadChanges, loadData, loadValue, keepAgain, recoverChanges, removeChange, saveData, saveValue, type Change, type Stored } from './local'
import { merge, plain } from './merge'
import { replay } from './replay'
import { addNotice, clearNotices } from './notices.svelte'
import { SERVER, store } from './store.svelte'
import { changed, dismissUndo, showError, toast } from './toasts.svelte'
import type { AuthInfo, Comment, Data } from './types'

const RETRY_MS = 5000
const MAX_RETRY_MS = 60_000
/** The status that the server has during maintenance. */
const CLOSED = 503
const CLOSED_RETRY_MS = 15_000

export const connection = $state({
  online: true,
  /** Number of changes that were not sent yet. */
  waiting: 0,
  /** How many of those can still be undone, which is why they wait. */
  held: 0,
  /** Whether the latest state was loaded since opening the app. */
  loaded: false,
  /** Increases when something may have changed elsewhere, for what isn't part of the state. */
  loads: 0,
  /** This browser can't store the changes that wait, so the page has to stay open. */
  unsaved: false,
  /** Something between us and the server wants people to sign in first. */
  blocked: false,
  /** The server can be reached, but fails to save this change. */
  stuck: undefined as { change: Change; attempts: number } | undefined,
  /** What people should know while the server is closed for maintenance. */
  closed: undefined as string | undefined,
})

/** Changes that are being stored. */
let saving = 0
/** Increases with every local change, to recognize outdated responses. */
let revision = 0
let dragging = false
let events: EventSource | undefined

const EMPTY: Data = { user: null, projects: [], sections: [], members: {}, tasks: [], labels: [], templates: [], server: SERVER, comments: {}, unread: [], doubles: [], mentioned: [], waits_elsewhere: [] }

function localData(): Data {
  const { user, projects, sections, members, tasks, labels, templates, server, comments, unread, doubles, mentioned, waits_elsewhere } = store
  return plain({ user, projects, sections, members, tasks, labels, templates, server, comments, unread, doubles, mentioned, waits_elsewhere }, shown && { ...shown.data, comments: undefined })
}

/**
 * What was put in the store last, and when, to only touch what differs from that.
 * The tag is there when it's what the server has, to not load the same again.
 */
let shown: { data: Data; revision: number; tag?: string } | undefined
const tagShown = () => (shown?.revision === revision ? shown.tag : undefined)

/** Show other data. Lists keep what stayed the same, so that it isn't drawn again. */
function show(data: Omit<Data, 'comments'> & { comments?: Data['comments'] }, tag?: string) {
  const before = shown?.revision === revision ? { ...shown.data, comments: store.comments } : localData()
  if (data.comments && before.comments === store.comments) before.comments = plain(store.comments)
  merge(store, before, data)
  shown = { data: { ...before, ...data }, revision, tag }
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
  const user = store.user?.id
  // The session can end right before, and then there is nobody to keep it for.
  if (!steps.length || !user) return
  changed()
  revision++
  for (const { apply } of steps) apply()
  connection.waiting += steps.length
  saving += steps.length
  addChanges(steps.map(({ method, path, body, name }) => ({ user, method, path, body: $state.snapshot(body), name, at: Date.now() }))).finally(() => {
    saving -= steps.length
    connection.unsaved = atRisk()
    synchronize()
  })
  announce = true
  saveSoon()
  // Ask the browser not to clean up, now that it holds something of value.
  if (!connection.online) navigator.storage?.persist?.()
}

// Changes that can't be undone on the server wait here for a moment.

/** When they are sent anyway, such as when the page was closed. */
export const HOLD_SECONDS = 30
/** Those that don't have to wait any longer, by when they would be sent. */
const released = new Set<number>()
const holding = new Map<number, { path: string; user: string }>()
/** Undone while they couldn't be taken out of the queue, such as on a full disk. Never sent. */
const undone = new Set<number>()
const isHeld = ({ after }: Change) => !!after && after > Date.now() && !released.has(after) && !leftBehind().includes(after)

const LEFT = 'released'
/** Those of pages that closed, which nobody can undo anymore. */
function leftBehind(): number[] {
  try {
    return JSON.parse(localStorage.getItem(LEFT) ?? '[]').filter((after: number) => after > Date.now())
  } catch {
    return []
  }
}

/** Send them now. */
function release(after?: number) {
  for (const each of after ? [after] : [...holding.keys()]) if (holding.delete(each)) released.add(each)
}

/** Delete something, but only tell the server once it's too late to undo that. */
export function deleteLater(path: string, name: string, apply: () => void, restore: () => void) {
  const user = store.user?.id
  if (!user) return { send() {}, undo: async () => false }
  changed()
  revision++
  apply()
  let after = Date.now() + HOLD_SECONDS * 1000
  while (holding.has(after)) after++
  holding.set(after, { path, user })
  connection.waiting++
  connection.held++
  saving++
  const stored = addChanges([{ user, method: 'DELETE', path, name, at: Date.now(), after }]).finally(() => {
    saving--
    connection.unsaved = atRisk()
    synchronize()
  })
  announce = true
  saveSoon()
  return {
    send() {
      if (!holding.has(after)) return
      release(after)
      synchronize()
    },
    /** Returns whether that was still possible. */
    async undo(): Promise<boolean> {
      // From here on, closing the page doesn't send it.
      if (!holding.delete(after)) return false
      await stored
      let done = false
      // Not while it's being sent.
      await exclusively(async () => {
        try {
          const change = (await loadChanges(user)).find((change) => change.after === after)
          if (!change || store.user?.id !== user) return
          await removeChange(change)
        } catch {
          undone.add(after)
        }
        revision++
        restore()
        done = true
      })
      announce = true
      saveSoon()
      synchronize()
      return done
    },
  }
}
// It's what someone wanted, and nobody can undo it anymore.
addEventListener('pagehide', () => {
  if (!holding.size) return
  // When this doesn't work they are sent a bit later.
  keep(LEFT, JSON.stringify([...leftBehind(), ...holding.keys()]))
  // It stays in the queue too, for when this doesn't arrive. Never overtake other
  // changes, such as those that move tasks out of a project that is deleted.
  if (connection.waiting <= holding.size) for (const { path, user } of holding.values()) fetch(`/api${path}`, { method: 'DELETE', headers: { 'x-wobbo-user': user }, keepalive: true }).catch(() => {})
  release()
})

// Storing the state takes a while when there is a lot, so it is done once for
// changes that follow each other quickly. The changes themselves don't wait.

let saveTimer: ReturnType<typeof setTimeout> | undefined
/** Whether it has changes from this tab, which others don't have yet. */
let announce = false
function saveSoon() {
  saveTimer ??= setTimeout(saveNow, 250)
}
function saveNow() {
  clearTimeout(saveTimer)
  saveTimer = undefined
  if (!store.user) return
  const tell = announce
  announce = false
  // Copying everything takes a while, so remember it for when the state is loaded.
  if (shown?.revision !== revision) shown = { data: localData(), revision }
  // Without storage, the app still works while it is open.
  saveData({ ...shown.data, comments: plain(store.comments), tag: shown.tag }).then(() => tell && tabs.postMessage('changed'), () => {})
}
addEventListener('pagehide', () => saveTimer && saveNow())
addEventListener('beforeunload', (event) => atRisk() && event.preventDefault())

/**
 * Do something that needs a connection. Resolves to undefined after showing a
 * message when it fails, or with `refused` when the server says no.
 */
export async function request<T = true>(method: string, path: string, body?: unknown, refused: (error: Error) => void = showError): Promise<T | undefined> {
  // It may build on earlier changes.
  release()
  // Also when it can still be undone in another tab.
  if (store.user) for (const { after } of (await loadChanges(store.user.id).catch(() => [])).filter(isHeld)) released.add(after!)
  await synchronize()
  const { online } = connection
  try {
    if (connection.closed && connection.waiting) throw new ApiError(connection.closed, CLOSED)
    if (connection.stuck) throw new ApiError("Earlier changes have to be saved first, but the server can’t do that right now. Try again later", 500)
    if (connection.waiting) throw new ApiError("This isn’t possible while offline", 0)
    const result = await api<T>(method, path, body)
    if (path === '/auth/logout' || path === '/me/delete') {
      clearNotices()
      forgetDrafts()
    }
    await synchronize()
    return result ?? (true as T)
  } catch (error) {
    if (isUnreachable(error)) {
      disconnected(error)
      // It may have arrived, with only the answer getting lost.
      toast(online ? 'The connection was lost. Check whether this worked, as it may have.' : "This isn’t possible while offline", { error: true })
    } else {
      refused(error as Error)
    }
  }
}

/** Load something that isn't part of the state, or what it was last time. */
export async function load<T>(path: string): Promise<T | undefined> {
  const started = session
  try {
    const result = await api<T>('GET', path)
    // Not for everything that is ever searched for, or after signing out.
    if (started === session && !path.includes('search=')) saveValue(path, result).catch(() => {})
    return result
  } catch (error) {
    if ((error as ApiError).status === CLOSED) closed(error as ApiError)
    else if (isUnreachable(error)) disconnected(error)
    else throw error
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
    retry()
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
  let changes: Change[]
  try {
    changes = await loadChanges(user)
  } catch {
    // There may be some, so don't load the state over them.
    connection.waiting = Math.max(connection.waiting, 1)
    return retry()
  }
  // Another tab may have dealt with it.
  if (!changes.some(({ id }) => id === connection.stuck?.change.id)) connection.stuck = undefined
  let sent = 0
  let held = 0
  for (const change of changes) {
    const gone = undone.has(change.after ?? 0)
    if (!gone && isHeld(change)) {
      held++
      retry(change.after! - Date.now())
      continue
    }
    if (!gone && !(await send(change))) break
    await removeChange(change)
    sent++
    // Shows that it gets somewhere when there are many.
    connection.waiting = changes.length - sent + saving
  }
  connection.unsaved = atRisk()
  connection.held = held
  connection.waiting = changes.length - sent + saving
  if (sent) tabs.postMessage('changed')
}

/** Send a change. Returns whether it is dealt with. */
async function send(change: Change): Promise<boolean> {
  try {
    await api(change.method, change.path, change.body, change.user, undefined, change.at)
  } catch (error) {
    if (await isTemporary(error, change)) return false
    const { status, message } = error as ApiError
    // Deleting or completing what is gone already is fine.
    if (!(status === 404 && (change.method === 'DELETE' || change.path.endsWith('/complete')))) {
      const rescued = await rescue(change, error as ApiError)
      if (rescued === 'later') return false
      if (!rescued) refuse(change, status === 404 ? 'it no longer exists' : message)
    }
  }
  connection.stuck = undefined
  connected()
  return true
}

/** Whether to try again later. Never give up on a change when the server is to blame. */
async function isTemporary(error: unknown, change: Change): Promise<boolean> {
  const { status } = error as ApiError
  // Something between us and the server can refuse or lose a single request, such
  // as a proxy with a limit. That shouldn't hold up everything after it forever.
  if (status === 0 && !(await isReachable())) {
    disconnected(error)
    return true
  }
  if (status === 401) {
    await signedOut()
    return true
  }
  if (status === CLOSED) {
    closed(error as ApiError)
    return true
  }
  if (status && status < 500 && status !== 408 && status !== 429) return false
  const attempts = connection.stuck?.change.id === change.id ? connection.stuck!.attempts : 0
  connection.stuck = { change, attempts: attempts + 1 }
  connection.online = true
  retry(Math.min(RETRY_MS * 2 ** attempts, MAX_RETRY_MS))
  return true
}

export const isReachable = () => api('GET', '/auth', undefined, undefined, 5000).then(() => true, (error) => !isUnreachable(error))

/** Say that a change is not going to be saved, along with what was written. */
function refuse({ user, name, body }: Change, reason: string) {
  const { content, description } = (body ?? {}) as Record<string, string | undefined>
  addNotice(user, `Couldn’t save ${name ? `“${plainOf(name)}”` : 'a change'}: ${reason}`, [content, description].filter(Boolean).join('\n\n') || undefined)
}

/** Give up on the change that the server fails to save, to get on with the rest. */
export async function skipStuck() {
  const { stuck } = connection
  if (!stuck) return
  await removeChange(stuck.change)
  refuse(stuck.change, 'the server failed, so it was skipped')
  connection.stuck = undefined
  synchronize()
}

/** Keep a new task when the place or person it was meant for is gone. */
async function rescue(change: Change, { status, message }: ApiError): Promise<boolean | 'later'> {
  const { method, path, body, user, at } = change
  if (method !== 'POST' || path !== '/tasks') return false
  const { project_id, section_id, parent_id, assignee_id, ...rest } = body as Record<string, unknown>
  const attempts: [Record<string, unknown>, string][] = []
  const moved = status === 404 || /section|part of|subtask/i.test(message)
  const project = store.projects.find(({ id }) => id === project_id)
  const place = `to ${project ? `“${project.name}”` : 'its project'}, because its ${parent_id ? 'parent task' : 'section'} is gone`
  if (moved && project_id && (section_id || parent_id)) attempts.push([{ ...rest, project_id, assignee_id }, place])
  if (assignee_id) {
    attempts.push([{ ...rest, project_id, section_id, parent_id }, 'without assigning it, because that person has no access to the project anymore'])
    if (project_id && (section_id || parent_id)) attempts.push([{ ...rest, project_id }, `${place}, and without assigning it`])
  }
  if (moved || assignee_id) attempts.push([rest, 'to your inbox, because its project is gone'])
  for (const [input, how] of attempts) {
    try {
      await api(method, path, input, user, undefined, at)
    } catch (error) {
      if (await isTemporary(error, change)) return 'later'
      continue
    }
    addNotice(user, `“${plainOf(String(rest.content))}” was added ${how}`)
    return true
  }
  return false
}

async function loadState() {
  // The server doesn't know about these changes yet.
  if (connection.waiting || dragging) return
  const started = revision
  const known = tagShown()
  let data: Omit<Data, 'comments'> | undefined
  let tag: string | undefined
  try {
    ;({ data, tag } = await apiChanged<Omit<Data, 'comments'>>('/state', known))
  } catch (error) {
    if ((error as ApiError).status === 401) await signedOut()
    else if (isUnreachable(error)) disconnected(error)
    else if ((error as ApiError).status === CLOSED) closed(error as ApiError)
    else retry()
    return
  }
  connected()
  if (!data) {
    if (started !== revision || dragging) return
    // Another tab replaced what this was about.
    if (tagShown() !== known) return void (again = true)
    connection.loads++
    connection.loaded = true
    return void loadMissingComments()
  }
  // Another tab may have made changes in the meantime.
  const others = await loadChanges(data.user!.id).catch(() => [undefined])
  if (started !== revision || dragging || others.length) return
  show(data, tag)
  connection.loads++
  connection.loaded = true
  saveSoon()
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
    saveSoon()
  } catch (error) {
    if (isUnreachable(error)) disconnected(error)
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
  const missing = [...counts].filter(([id, count]) => count !== (store.comments[id]?.length ?? 0)).map(([id]) => id)
  if (missing.length < 5) {
    for (const id of missing) await loadComments(id)
    return
  }
  const started = revision
  try {
    const comments = await api<Data['comments']>('GET', '/comments')
    if (started !== revision || connection.waiting) return
    store.comments = comments
    saveSoon()
  } catch (error) {
    if (isUnreachable(error)) disconnected(error)
  }
}

// Connection.

let retryTimer: ReturnType<typeof setTimeout> | undefined
let retryAt = 0
/** Check again in a while. */
function retry(after = RETRY_MS) {
  // Keep an earlier one. Browsers reconnect to events more often than this, and
  // would postpone it forever.
  const at = Date.now() + after
  if (retryTimer && retryAt <= at) return
  clearTimeout(retryTimer)
  retryAt = at
  retryTimer = setTimeout(() => {
    retryTimer = undefined
    synchronize()
  }, after)
}

function disconnected(error?: unknown) {
  connection.online = false
  connection.blocked = error instanceof ApiError && error.blocked
  retry()
}

/** Changes stay here until the server opens again, and says so. */
function closed({ message }: ApiError) {
  connected()
  connection.closed = message
  retry(CLOSED_RETRY_MS)
}

function connected() {
  connection.online = true
  connection.blocked = false
  connection.closed = undefined
  if (!events && !(document.hidden && resting)) listen()
}

// Browsers only allow a few connections to a server at once, for all tabs
// together. So tabs that aren't visible stop listening, and check now and then.
let resting = false
let rest: ReturnType<typeof setTimeout> | undefined
function onVisibility() {
  clearTimeout(rest)
  if (!document.hidden) {
    resting = false
    return synchronizeSoon()
  }
  rest = setTimeout(() => {
    resting = true
    events?.close()
    events = undefined
  }, 10_000)
}
setInterval(() => resting && synchronizeSoon(), 5 * 60_000)

/** How far the server is with an import, for who waits for it. */
export const importing = $state({ id: '', done: 0 })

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
  source.addEventListener('import', ({ data }: MessageEvent<string>) => {
    const [id, done] = data.split(' ')
    if (id === importing.id) importing.done = Number(done)
  })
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
addEventListener('offline', () => disconnected())
document.addEventListener('visibilitychange', onVisibility)

// Timers stand still while the device sleeps. The connection for live updates may
// be gone after that, without anything noticing.
let awake = Date.now()
setInterval(() => {
  const slept = Date.now() - awake > 60_000
  awake = Date.now()
  if (!slept || document.hidden) return
  events?.close()
  events = undefined
  synchronizeSoon()
}, 10_000)

// Other tabs share the stored data. They get a message when it changed.
const tabs = new BroadcastChannel('wobbo')
tabs.onmessage = async () => {
  const started = revision
  const { tag, ...data } = (await loadData().catch(() => undefined)) ?? ({} as Stored)
  if (!store.user || dragging || saving || saveTimer || started !== revision) return
  if (isUsable(data) && data.user?.id === store.user.id) {
    show(data, tag)
    const changes = await loadChanges(data.user.id).catch(() => undefined)
    if (changes) {
      connection.waiting = changes.length + saving
      connection.held = changes.filter(isHeld).length
    }
    if (changes && !changes.length && connection.stuck) synchronizeSoon()
  } else {
    synchronizeSoon()
  }
}

// Starting.

/** Start the app, or start over after signing in. */
export async function start() {
  await recoverChanges().catch(() => {})
  const { tag, ...data } = (await loadData().catch(() => undefined)) ?? ({} as Stored)
  if (isUsable(data)) {
    // The app may have closed before it could store what these changed.
    const saved = await loadValue<number>('saved').catch(() => undefined)
    const missing = saved ? (await loadChanges(data.user!.id).catch(() => [])).filter(({ at }) => at && at >= saved) : []
    if (missing.length) replay(data, missing)
    // Show what we have right away, the rest can follow. An older version may
    // have stored less.
    Object.assign(store, EMPTY, data)
    shown = { data: { ...EMPTY, ...data }, revision, tag }
  } else {
    try {
      Object.assign(store, EMPTY, await api<Data>('GET', '/state'))
      await saveData(localData()).catch(() => {})
    } catch (error) {
      if (![401, CLOSED].includes((error as ApiError).status)) throw error
      store.auth = await api<AuthInfo>('GET', '/auth')
      Object.assign(store, EMPTY)
    }
  }
  if (store.user) {
    connection.waiting = (await loadChanges(store.user.id).catch(() => [undefined])).length + saving
    synchronizeSoon()
  }
  store.ready = true
}

/** Called when the session ended, while there is still something to save what is being typed. */
export const onSignedOut = new Set<() => void>()

/** Increases when a session ends, as what was asked for in it can still arrive. */
let session = 0
/** The session ended. Changes that were not sent stay until the next one. */
async function signedOut() {
  const until = store.user?.demo_until
  if (until && until <= Date.now()) toast('Your demo is over, so its account is deleted', { seconds: 60 })
  session++
  for (const save of onSignedOut) save()
  dismissUndo()
  events?.close()
  events = undefined
  clearTimeout(saveTimer)
  saveTimer = undefined
  connection.loaded = false
  connection.stuck = undefined
  shown = undefined
  await clearData().catch(() => {})
  tabs.postMessage('changed')
  await start().finally(keepAgain)
}
