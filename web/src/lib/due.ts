// When to remind of tasks. The server does the same, see src/notify.rs.

import { addDays, format, formatTime, localDate } from './dates'
import type { Task } from './types'

/** What the clock says, like the date and time of tasks. */
export const minute = (at: number) => `${localDate(at)}T${new Date(at).toTimeString().slice(0, 5)}`

/** Tasks for the user whose time came after `since`, up to `until`. */
export const dueBetween = (tasks: Task[], userId: string, since: string, until: string) =>
  tasks.filter((task) => {
    if (!task.due_date || !task.due_time || (task.assignee_id && task.assignee_id !== userId)) return false
    const due = `${task.due_date}T${task.due_time}`
    return since < due && due <= until
  })

/**
 * The same for some minutes later. An hour is really an hour when the clocks
 * change, but a day later it is the same time.
 */
export function minuteAfter(at: number, minutes: number): string {
  const days = Math.floor(minutes / 1440)
  const [date, time] = minute(at + (minutes - days * 1440) * 60_000).split('T')
  return `${addDays(date, days)}T${time}`
}

/** When a task is due, as the server says it too. */
export function describeDue(date: string, time: string, today: string): string {
  if (date === today) return formatTime(time)
  const day = date === addDays(today, 1) ? 'Tomorrow' : format(date, { weekday: 'long', day: 'numeric', month: 'long' })
  return `${day} at ${formatTime(time)}`
}
