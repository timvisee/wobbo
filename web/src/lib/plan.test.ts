import { expect, test } from 'vitest'
import { addDays } from './dates'
import { arrange, describeDay, toPlan, usualPace, worthPlanning } from './plan'
import type { Task } from './types'

const TODAY = '2026-01-07' // A Wednesday.
let last = 0
const task = (content: string, details: Partial<Task> = {}): Task => ({
  id: content, content, description: '', project_id: 'own', section_id: null, parent_id: null, priority: 4, due_date: null, due_time: null,
  recurrence: null, assignee_id: null, created_by: 'me', position: ++last, completed_at: null, created_at: 0, labels: [], turns: [], last_done_at: null, guest_name: null, wait_until: null, waits_for: null, comment_count: 0, ...details,
})
const plan = (...tasks: Task[]) => toPlan(tasks, TODAY, 'me', new Set(['own'])).map(({ task, reason }) => `${reason} ${task.content}`)

test('goes from overdue to today and suggestions', () => {
  expect(plan(
    task('someday'), task('urgent', { priority: 1 }), task('thursday', { due_date: '2026-01-08' }), task('next week', { due_date: '2026-01-14' }),
    task('noon', { due_date: TODAY, due_time: '12:00' }), task('any time', { due_date: TODAY }), task('late', { due_date: '2026-01-02' }), task('later', { due_date: '2025-12-31' }),
  )).toEqual(['overdue later', 'overdue late', 'today noon', 'today any time', 'soon thursday', 'important urgent'])
})

test('leaves out what others do, and what comes back by itself', () => {
  const due_date = TODAY
  expect(plan(
    task('mine', { due_date, project_id: 'shared', assignee_id: 'me' }), task('theirs', { due_date, assignee_id: 'other' }), task('nobody', { due_date, project_id: 'shared' }),
    task('daily', { due_date: addDays(TODAY, 1), recurrence: 'FREQ=DAILY' }), task('daily today', { due_date, recurrence: 'FREQ=DAILY' }),
  )).toEqual(['today mine', 'today daily today'])
})

test('only comes up when there is something to choose', () => {
  const items = (...tasks: Task[]) => worthPlanning(toPlan(tasks, TODAY, 'me', new Set(['own'])))
  const today = () => task('x', { due_date: TODAY })
  expect(items()).toBe(false)
  expect(items(today(), today(), task('urgent', { priority: 1 }))).toBe(false)
  expect(items(today(), today(), today())).toBe(true)
  expect(items(task('late', { due_date: '2026-01-01' }))).toBe(true)
})

test('the usual pace', () => {
  const times = (count: number, back: number) => Array<string>(count).fill(addDays(TODAY, -back))
  expect(usualPace([], TODAY)).toBe(null)
  expect(usualPace([...times(4, 1), ...times(9, 5)], TODAY), 'too short ago').toBe(null)
  // Wednesdays, of which one was exceptional.
  expect(usualPace([...times(3, 7), ...times(4, 14), ...times(30, 21), ...times(3, 28), ...times(9, 0)], TODAY)).toEqual({ count: 4, when: 'on a Wednesday' })
  // Not enough of those, or never on that day.
  expect(usualPace([1, 2, 5, 6, 8, 15].flatMap((back) => times(2, back)), TODAY)).toEqual({ count: 2, when: 'a day' })
  expect(usualPace([...times(2, 1), ...times(2, 40)], TODAY)).toBe(null)
})

test('describes the day', () => {
  const pace = { count: 5, when: 'a day' }
  expect(describeDay(3, 0, null)).toEqual({ text: '3 planned', over: false })
  expect(describeDay(3, 2, pace)).toEqual({ text: '2 done, 3 planned. You usually finish about 5 a day.', over: false })
  expect(describeDay(6, 0, pace).over).toBe(true)
  expect(describeDay(0, 9, pace), 'nothing left to move').toEqual({ text: '9 done, more than usual.', over: false })
  expect(describeDay(0, 0, pace).text).toBe('Nothing planned yet. You usually finish about 5 a day.')
})

test('keeps the chosen order, and the clock', () => {
  const tasks = [task('a'), task('b'), task('c'), task('9', { due_time: '09:00' }), task('17', { due_time: '17:00' })]
  const order = (...ids: string[]) => arrange(tasks, ids).map(({ id }) => id)
  expect(order('c', 'b', 'a', '9', '17')).toEqual(['c', 'b', 'a', '9', '17'])
  expect(order('17', 'c', '9', 'a', 'b')).toEqual(['9', 'c', '17', 'a', 'b'])
  expect(order('c'), 'new ones go last').toEqual(['c', 'a', 'b', '9', '17'])
  expect(order('gone', '17', 'b')).toEqual(['9', 'b', 'a', 'c', '17'])
})

test('brings up flexible chores once it is a good time', () => {
  const recurrence = 'FREQ=WEEKLY;INTERVAL=4;FLEX=1'
  expect(plan(
    task('early', { due_date: addDays(TODAY, 20), recurrence }), task('good', { due_date: addDays(TODAY, 3), recurrence }),
    task('been a while', { due_date: addDays(TODAY, -30), recurrence }), task('today', { due_date: TODAY }),
  )).toEqual(['today today', 'good been a while', 'good good'])
})
