// Loads what a link gives access to, and sends what the guest does. Changes are
// kept on the device until they are sent, and so is the list itself, for a shop
// without reception.

import { plainOf } from '../lib/prose'
import { ApiError, api } from '../lib/api'
import { copy } from '../lib/clipboard'
import { dismiss, toast, toasts } from '../lib/toasts.svelte'
import { newId } from '../lib/id'
import { remembered, store as app } from '../lib/store.svelte'
import { momentIn } from '../wall/wall'
import { type Change, type View, applyChanges, toRequest } from './changes'

const token = location.pathname.split('/')[2] ?? ''
const base = `/shared/${encodeURIComponent(token)}`
const KEY = `guest-changes ${token.slice(0, 16)}`
const VIEW_KEY = `guest-view ${token.slice(0, 16)}`

function stored<T>(key: string, otherwise: T): T {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null') ?? otherwise
  } catch {
    return otherwise
  }
}
/** Other tabs with the same list keep theirs in the same place. */
const storedChanges = () => stored<Change[]>(KEY, [])
/** What the list looked like the last time. */
const before = stored<View | null>(VIEW_KEY, null)

export const guest = $state({
  status: (before ? 'ready' : 'loading') as 'loading' | 'locked' | 'gone' | 'ready',
  online: true,
  /** What to know while the server is closed for maintenance. */
  closed: '',
  /** Who is signed in to this browser. */
  user: (before?.user ?? null) as { id: string; name: string } | null,
  /** What the server sent last. */
  server: before as View | null,
  /** Not sent yet. */
  waiting: [] as Change[],
  /** Sent, but maybe not part of what we have from the server. */
  sent: [] as Change[],
  /** IDs of tasks that the server didn't want. */
  refused: [] as string[],
})

/** The list may be from another day when there is no connection. */
function dayOf({ today, timezone }: View): string {
  // Look again when the day changes here.
  void app.today
  if (guest.online || !timezone) return today
  const { date } = momentIn(timezone, Date.now())
  return date > today ? date : today
}
const view = $derived(guest.server && applyChanges({ ...guest.server, today: dayOf(guest.server) }, [...guest.sent, ...guest.waiting]))
export const current = () => view

function store(changes: Change[]): boolean {
  try {
    if (changes.length) localStorage.setItem(KEY, JSON.stringify(changes))
    else localStorage.removeItem(KEY)
    return true
  } catch {
    // They are still sent, as long as the page stays open.
    return false
  }
}
/** Every change that this tab knows from the device, or put there. */
const kept = new Set<string>()
/** Take over what other tabs didn't send, as those may be closed by now. */
function adopt() {
  const all = storedChanges()
  if (all.some(({ key }) => !key)) store(all.map((change) => ({ ...change, key: (change.key ??= newId()) })))
  const others = all.filter(({ key }) => !kept.has(key!))
  for (const { key } of others) kept.add(key!)
  guest.waiting.push(...others)
}
adopt()

/** Includes what was sent since, as there may be no connection to see that come back. */
function keepView() {
  try {
    if (guest.server) localStorage.setItem(VIEW_KEY, JSON.stringify({ ...applyChanges(guest.server, guest.sent), user: guest.user }))
    else localStorage.removeItem(VIEW_KEY)
  } catch {
    // Then it only opens with a connection.
  }
}

/** Do things under another name than that of the account. */
export const incognito = remembered<'' | 'yes'>('guest-incognito', '')
/** The account that changes are made with. */
export const account = () => (incognito.value ? null : guest.user)

export function change(...changes: Change[]) {
  const as = account()?.id
  const added = changes.map((change) => ({ ...change, key: newId(), ...(as && { as }) }))
  guest.waiting.push(...added)
  if (store([...storedChanges(), ...added])) for (const { key } of added) kept.add(key)
  void send()
}

/** What an error means for the page. Returns whether it's just the connection. */
function failed(error: unknown): boolean {
  const status = error instanceof ApiError ? error.status : 0
  if (status === 401 || status === 404) {
    guest.status = status === 401 ? 'locked' : 'gone'
    guest.server = null
    keepView()
    close()
    return false
  }
  guest.online = false
  guest.closed = status === 503 ? (error as ApiError).message : ''
  retry()
  return true
}

let attempts = 0
let timer: ReturnType<typeof setTimeout> | undefined
function retry() {
  clearTimeout(timer)
  timer = setTimeout(load, Math.min(1000 * 2 ** attempts++, 10_000))
}

/** What was typed in those that were refused. One message has all of it, as only a few of those fit. */
let lost: string[] = []
/** Nothing is lost without saying so: tell what it was, and how to get it back. */
function refused(change: Change, reason: string) {
  const known = guest.server?.tasks.find(({ id }) => id === change.id)?.content
  const input = change.kind === 'add' || change.kind === 'edit' ? change.input : undefined
  if (change.kind === 'add') guest.refused.push(change.id)
  const typed = [input?.content, input?.description].filter(Boolean).join('\n')
  const name = plainOf(input?.content ?? known ?? '')
  const what = name ? `“${name.length > 40 ? `${name.slice(0, 40)}…` : name}”` : 'a change'
  if (!typed) return toast(`Couldn’t save ${what}: ${reason}`, { error: true })
  const all = [...lost, typed]
  for (const { id, keep } of [...toasts]) if (keep) dismiss(id)
  lost = all
  toast(`Couldn’t save ${all.length > 1 ? `${all.length} changes` : what}: ${reason}`, {
    error: true, seconds: 600, action: { label: 'Copy', run: () => void copy(all.join('\n')) }, ongone: () => (lost = []),
  })
}

let sending = false
async function send() {
  if (sending || guest.status !== 'ready') return
  sending = true
  try {
    while (guest.waiting.length) {
      const next = $state.snapshot(guest.waiting[0]) as Change
      // Another tab was first.
      if (kept.has(next.key!) && !storedChanges().some(({ key }) => key === next.key)) {
        guest.waiting.shift()
        continue
      }
      const [method, path, body] = toRequest(next)
      try {
        await api(method, base + path, body, next.as)
        guest.sent.push(next)
        keepView()
      } catch (error) {
        const status = (error as ApiError).status
        if (!status || status >= 500 || status === 408 || status === 429 || status === 401) return void failed(error)
        // The link itself may be gone. Then there is no point in going on.
        if (status === 404 && !(await load())) return
        refused(next, (error as Error).message)
      }
      guest.waiting.shift()
      store(storedChanges().filter(({ key }) => key !== next.key))
    }
  } finally {
    sending = false
  }
  if (guest.sent.length) await load()
}

function show(next: View, seen: number) {
  guest.server = next
  guest.sent.splice(0, seen)
  guest.status = 'ready'
  guest.closed = ''
  guest.online = true
  keepView()
}

let loads = 0
/** Get everything again. Returns whether the link works. */
export async function load(): Promise<boolean> {
  clearTimeout(timer)
  const seen = guest.sent.length
  const mine = ++loads
  try {
    const view = await api<View>('GET', base)
    // An older answer that took longer.
    if (mine !== loads) return true
    guest.user = view.user ?? null
    show(view, seen)
  } catch (error) {
    failed(error)
    return false
  }
  listen()
  adopt()
  if (guest.waiting.length) void send()
  return true
}

let events: EventSource | undefined
function close() {
  events?.close()
  events = undefined
}
function listen() {
  if (events && events.readyState !== EventSource.CLOSED) return
  events = new EventSource(`/api${base}/events`)
  events.onmessage = ({ data }) => {
    attempts = 0
    show(JSON.parse(data), 0)
  }
  events.addEventListener('ended', () => {
    close()
    void load()
  })
  events.onerror = () => {
    close()
    // Which tells whether there is a connection. Waits longer each time, in case
    // events never work but the rest does.
    retry()
  }
}

export async function unlock(password: string) {
  await api('POST', `${base}/password`, { password })
  guest.status = 'loading'
  await load()
}

/** With another connection for what happens from now on, as the one before may be broken without telling. */
function again() {
  if (guest.status === 'locked') return
  close()
  void load()
}
// Phones stop pages in the background, so what we have may be old.
document.addEventListener('visibilitychange', () => { if (!document.hidden) again() })
addEventListener('online', again)
setInterval(() => { if (!document.hidden && guest.status === 'ready' && guest.online) void load() }, 60_000)
void load()
