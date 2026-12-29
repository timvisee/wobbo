// Reminds of tasks when their time comes, for as long as the app is open.

import { localDate } from './dates'
import { openTask } from './router.svelte'
import { activeProjects, availableTasks, remembered, store } from './store.svelte'
import { toast } from './toasts.svelte'
import type { Task } from './types'

const CHECK_MS = 10_000
/** Catch up after the device was asleep, but not on what is long gone. */
const LATE_MS = 60 * 60 * 1000

/** Whether this device gives reminders. */
export const reminders = remembered<'on' | 'off'>('reminders', 'off')

/** Notifications only exist on HTTPS and localhost. */
export const canNotify = 'Notification' in globalThis && isSecureContext

/** Turn reminders on, asking the browser for permission if possible. */
export async function enableReminders() {
  reminders.value = 'on'
  if (canNotify) await Notification.requestPermission()
}

const minute = (at: number) => `${localDate(at)}T${new Date(at).toTimeString().slice(0, 5)}`

/** Tasks for the user whose time came after `since`, up to `until`. */
export const dueBetween = (tasks: Task[], userId: string, since: string, until: string) =>
  tasks.filter((task) => {
    if (!task.due_date || !task.due_time || (task.assignee_id && task.assignee_id !== userId)) return false
    const due = `${task.due_date}T${task.due_time}`
    return since < due && due <= until
  })

function check() {
  if (!store.user || reminders.value === 'off') return
  const now = Date.now()
  // Shared between tabs, so that only the first one to notice says something.
  const last = localStorage.getItem('reminded')
  const until = minute(now)
  if (last === until) return
  localStorage.setItem('reminded', until)
  const earliest = minute(now - LATE_MS)
  const since = last && last > earliest ? last : last ? earliest : minute(now - 60_000)
  const projects = new Set(activeProjects().map(({ id }) => id))
  const tasks = availableTasks().filter((task) => projects.has(task.project_id))
  for (const task of dueBetween(tasks, store.user.id, since, until)) remind(task)
}

async function remind({ id, content }: Task) {
  if (canNotify && Notification.permission === 'granted') {
    const options = { icon: '/icon.svg', tag: id, data: { task: id } }
    const worker = await navigator.serviceWorker?.getRegistration()
    if (worker) return worker.showNotification(content, options)
  }
  toast(`It's time: ${content}`, { action: { label: 'Open', run: () => openTask(id) }, seconds: 120 })
}

export function startReminders() {
  setInterval(check, CHECK_MS)
  // Timers may be paused in the background.
  document.addEventListener('visibilitychange', check)
  navigator.serviceWorker?.addEventListener('message', ({ data }) => {
    if (data.task && store.tasks.some(({ id }) => id === data.task)) openTask(data.task)
  })
}
