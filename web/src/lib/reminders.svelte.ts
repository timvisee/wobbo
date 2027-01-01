// Notifications on this device. The server sends them where the browser
// supports that, which also works while the app is closed. Otherwise the app
// itself reminds of tasks when their time comes, for as long as it is open.

import { plainOf } from './prose'
import { keep } from './keep'
import { completeTasks } from './actions'
import { api, isUnreachable } from './api'
import { describeDue, dueBetween, minute, minuteAfter } from './due'
import { go, openTask } from './router.svelte'
import { settings } from './settings.svelte'
import { activeProjects, availableTasks, remembered, store } from './store.svelte'
import { connection, synchronize } from './sync.svelte'
import { toast } from './toasts.svelte'
import type { Task } from './types'

const CHECK_MS = 10_000
/** Catch up after the device was asleep, but not on what is long gone. */
const LATE_MS = 60 * 60 * 1000

/** Whether this device gives reminders. */
export const reminders = remembered<'on' | 'off'>('reminders', 'off')
/** Whether the server sends them to this device. */
export const pushed = remembered<'on' | 'off'>('pushed', 'off')

/** Notifications only exist on HTTPS and localhost. */
export const canNotify = 'Notification' in globalThis && isSecureContext
const canPush = canNotify && 'PushManager' in globalThis && 'serviceWorker' in navigator

/** Turn reminders on, asking the browser for permission if possible. */
export async function enableReminders() {
  reminders.value = 'on'
  if (canNotify) await Notification.requestPermission()
  await subscribe()
}

export async function disableReminders() {
  reminders.value = 'off'
  const wasPushed = pushed.value === 'on'
  pushed.value = 'off'
  if (!wasPushed) return
  const worker = await navigator.serviceWorker.getRegistration()
  // The server also notices by itself once this is gone.
  await (await worker?.pushManager.getSubscription())?.unsubscribe()
  await api('DELETE', '/me/notifications/push').catch(() => {})
}

/** Let the server send notifications to this browser. Resolves to false if it can't be reached. */
async function subscribe(): Promise<boolean> {
  try {
    const worker = canPush && Notification.permission === 'granted' && (await navigator.serviceWorker.getRegistration())
    const server = worker && (await api<{ allowed: boolean; push_key: string }>('GET', '/me/notifications'))
    if (!worker || !server || !server.allowed) {
      pushed.value = 'off'
      return true
    }
    await navigator.serviceWorker.ready
    let current = await worker.pushManager.getSubscription()
    // It belongs to a server with another key, such as before it was installed again.
    if (current && keyOf(current) !== server.push_key) {
      await current.unsubscribe()
      current = null
    }
    current ??= await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: server.push_key })
    const { endpoint, keys } = current.toJSON()
    await api('PUT', '/me/notifications/push', { endpoint, ...keys })
    pushed.value = reminders.value
    return true
  } catch (error) {
    if (isUnreachable(error)) return false
    // Not every browser has a service for this.
    console.warn(error)
    pushed.value = 'off'
    return true
  }
}

const keyOf = ({ options }: PushSubscription) =>
  btoa(String.fromCharCode(...new Uint8Array(options.applicationServerKey ?? new ArrayBuffer(0)))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')

/** The user that this browser is known to be used by. */
let subscribed = ''
/** Browsers can change the subscription, and someone else may sign in, so repeat it for each visit. */
async function keepSubscribed(userId: string) {
  if (userId === subscribed) return
  subscribed = userId
  if (!(await subscribe())) subscribed = ''
}

/** Remember what was reminded of. Returns those that weren't before. */
function firstTime(tasks: Task[]): Task[] {
  const key = (task: Task) => `${task.id} ${task.due_date}T${task.due_time}`
  const known: string[] = JSON.parse(localStorage.getItem('reminded-of') ?? '[]')
  const found = tasks.filter((task) => !known.includes(key(task)))
  if (found.length) keep('reminded-of', JSON.stringify([...known, ...found.map(key)].slice(-200)))
  return found
}

function check() {
  if (!store.user || reminders.value === 'off') return
  keepSubscribed(store.user.id)
  const now = Date.now()
  // Shared between tabs, so that only the first one to notice says something.
  const last = localStorage.getItem('reminded')
  const until = minute(now)
  if (last === until) return
  keep('reminded', until)
  // The server does it, unless that can't reach us either.
  if (!settings().notify_due || (pushed.value === 'on' && connection.online)) return
  const earliest = minute(now - LATE_MS)
  const since = last && last > earliest ? last : last ? earliest : minute(now - 60_000)
  const projects = new Set(activeProjects().map(({ id }) => id))
  const tasks = availableTasks().filter((task) => projects.has(task.project_id))
  // Also at the time itself, for what was added too late to know about it earlier.
  const before = settings().notify_before
  const found = new Set(dueBetween(tasks, store.user.id, since, until))
  if (before) {
    const early = dueBetween(tasks, store.user.id, minuteAfter(new Date(since).getTime(), before), minuteAfter(now, before))
    for (const task of early) found.add(task)
  }
  for (const task of firstTime([...found])) remind(task)
}

async function remind({ id, content: marked, due_date, due_time }: Task) {
  const content = plainOf(marked)
  const when = describeDue(due_date!, due_time!, store.today)
  if (canNotify && Notification.permission === 'granted') {
    const options = { body: when, icon: '/notification.png', badge: '/badge.png', tag: id, data: { task: id, due: `${due_date}T${due_time}` } }
    const worker = await navigator.serviceWorker?.getRegistration()
    // The server can only remind again of what it knows to send here.
    const actions = [{ action: 'done', title: 'Done' }]
    if (worker) return worker.showNotification(content, { ...options, actions } as NotificationOptions)
  }
  toast(`${when}: ${content}`, { action: { label: 'Open', run: () => openTask(id) }, seconds: 120 })
}

async function clearShown() {
  const worker = await navigator.serviceWorker?.getRegistration()
  for (const shown of (await worker?.getNotifications?.()) ?? []) shown.close()
}

export function startReminders() {
  setInterval(check, CHECK_MS)
  // Timers may be paused in the background.
  document.addEventListener('visibilitychange', check)
  navigator.serviceWorker?.addEventListener('message', async ({ data }) => {
    const task = store.tasks.find(({ id }) => id === (data.task ?? data.done))
    // Done from a notification, without a connection.
    if (data.done) {
      if (task && task.completed_at === null && `${task.due_date}T${task.due_time}` === data.due) completeTasks([task])
    } else if (data.task) {
      // One that is new may not be here yet, as this rests in the background.
      if (!task) await synchronize()
      openTask(data.task)
    } else if (data.page && data.page !== '/') go(data.page)
  })
  let wasSignedIn = false
  $effect.root(() => {
    $effect(() => {
      if (store.user) {
        wasSignedIn = true
        return
      }
      // The server forgot this browser along with the session. Whoever signs in
      // next has to subscribe again, and shouldn't see what is left on the screen.
      subscribed = ''
      if (wasSignedIn) clearShown()
      wasSignedIn = false
    })
  })
}
