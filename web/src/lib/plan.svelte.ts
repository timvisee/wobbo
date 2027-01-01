// Going through the tasks of today one by one, see `Plan.svelte`.

import { untrack } from 'svelte'
import { isFlexible, isGoodTime } from './chores'
import { completeTasks, updateTask } from './actions'
import { nextOccurrence, ruleAfter } from './recurrence'
import { SUGGESTIONS, arrange, isSuggestion, toPlan, type Reason } from './plan'
import { settings, updateSettings } from './settings.svelte'
import { availableTasks, byDate, schedule, store, task as findTask } from './store.svelte'
import { connection } from './sync.svelte'
import type { Schedule, Task } from './types'
import { movedAlong } from './waiting'

/** What planning can change about a task. */
type Choice = Schedule & Pick<Task, 'wait_until'>

interface Decision {
  id: string
  reason: Reason
  /** What it was before, to go back. */
  before: Choice
  completed?: boolean
  /** Chosen for today. */
  today?: boolean
}

/** This visit. The choices themselves are saved right away, in the tasks. */
const session = $state<{ date: string; decisions: Decision[]; finished: boolean }>({ date: '', decisions: [], finished: false })
/** How to take back completing a task, by task. */
const uncomplete = new Map<string, () => void>()

const owned = () => new Set(store.projects.filter((project) => project.owner_id === store.user?.id).map(({ id }) => id))
/** Everything that is worth a look today. */
export const candidates = () => toPlan(availableTasks(), store.today, store.user!.id, owned())

/** Start, or continue when that was today. */
export function openPlan() {
  if (session.date === store.today) return
  session.date = store.today
  session.decisions = []
  session.finished = isPlanned()
}

/** Completing it was undone in the message about it. */
const takenBack = ({ id, completed, before }: Decision) => {
  const task = findTask(id)
  return !!completed && task?.completed_at === null && task.due_date === before.due_date
}

export function progress() {
  const made = session.decisions.filter((decision) => !takenBack(decision))
  const decided = new Set(made.map(({ id }) => id))
  const left = candidates().filter(({ task }) => !decided.has(task.id))
  const due = left.filter(({ reason }) => !isSuggestion(reason))
  const suggestions = left.filter(({ reason }) => isSuggestion(reason))
    .slice(0, Math.max(0, SUGGESTIONS - made.filter(({ reason }) => isSuggestion(reason)).length))
  const todo = session.finished ? [] : [...due, ...suggestions]
  return { current: todo.at(0), next: todo.length - 1, number: made.length + 1, total: made.length + todo.length, canGoBack: made.length > 0 }
}

/** Tasks that were chosen for today so far, or all of them in the end. */
export function chosen(): Task[] {
  const undecided = new Set(session.finished ? [] : candidates().map(({ task }) => task.id))
  for (const { id } of session.decisions) undecided.delete(id)
  return myDay().filter((task) => !undecided.has(task.id))
}

function decide(task: Task, reason: Reason, { completed = false, today = false } = {}) {
  session.decisions = [...session.decisions.filter(({ id }) => id !== task.id), { id: task.id, reason, before: { ...schedule(task), wait_until: task.wait_until }, completed, today }]
}

/**
 * Finish once every task had its turn. Not while the latest tasks are still on their
 * way, as what this device remembers may not be all of it.
 */
export function finishWhenDone() {
  const latest = connection.loaded || !connection.online
  if (latest && !session.finished && session.decisions.length && !progress().current) untrack(finishPlan)
}

/** Change the date of a task, or keep what it has. */
export function choose(task: Task, reason: Reason, to: Partial<Choice> = {}) {
  const today = to.due_date === store.today
  decide(task, reason, { today })
  // Now is as good a time as its date, which tells how long it has been.
  if (today && isFlexible(task)) {
    const { due_date: _, ...rest } = to
    to = rest
  }
  const changed = (Object.keys(to) as (keyof Choice)[]).some((key) => to[key] !== task[key])
  if (changed) updateTask(task, to)
}

/** Not this time: leave out this occurrence, or take off the date. */
export function letGo(task: Task, reason: Reason) {
  const next = skipTo(task)
  if (!next) return choose(task, reason, { due_date: null, due_time: null, recurrence: null })
  // The rest moves along just like when it's completed.
  choose(task, reason, {
    due_date: next,
    recurrence: ruleAfter(task.recurrence!, task.due_date!, next),
    wait_until: movedAlong(task.wait_until, task.due_date!, next),
  })
}
export const skipTo = ({ recurrence, due_date }: Task) => (recurrence && due_date ? nextOccurrence(recurrence, due_date, store.today) : null)

export function completeNow(task: Task, reason: Reason) {
  decide(task, reason, { completed: true })
  uncomplete.set(task.id, completeTasks([task]))
}

/** Take back the last choice. */
export function goBack() {
  session.finished = false
  const last = session.decisions.findLast((decision) => !takenBack(decision))
  session.decisions = session.decisions.slice(0, last ? session.decisions.indexOf(last) : 0)
  if (!last) return
  const task = findTask(last.id)
  if (last.completed) uncomplete.get(last.id)?.()
  else if (task && (Object.keys(last.before) as (keyof Choice)[]).some((key) => last.before[key] !== task[key])) updateTask(task, last.before)
}

export function finishPlan() {
  session.finished = true
  saveOrder(myDay().map(({ id }) => id))
}
export function planAgain() {
  session.decisions = []
  session.finished = false
}

// The order of today. It's only kept for the day itself.

/** As many as fit with the other settings. More than that is hardly a plan. */
const MAX_ORDERED = 50
const plannedOrder = () => { const { planned } = settings(); return planned?.date === store.today ? planned.ids : null }
export const isPlanned = () => plannedOrder() !== null
export const saveOrder = (ids: string[]) => updateSettings({ planned: { date: store.today, ids: ids.slice(0, MAX_ORDERED) } })

/** What is due today, in the chosen order if there is one. Flexible tasks only when they were chosen. */
export function todaysTasks(from = availableTasks()): Task[] {
  const ids = plannedOrder()
  const picked = new Set([...(ids ?? []), ...(session.date === store.today ? session.decisions.filter(({ today }) => today).map(({ id }) => id) : [])])
  const tasks = from
    .filter((task) => (isFlexible(task) ? picked.has(task.id) && isGoodTime(task, store.today) : task.due_date === store.today))
    .sort(byDate)
  return ids ? arrange(tasks, ids) : tasks
}

/** The same, without what others are going to do. */
export const myDay = () => todaysTasks().filter(({ assignee_id }) => !assignee_id || assignee_id === store.user!.id)
