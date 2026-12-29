import { expect, test } from 'vitest'
import { columns, coming, isDark, late, momentIn, splitTime, type WallTask, type WallView, width } from './wall'

const TODAY = '2027-01-05'
const task = (content: string, more: Partial<WallTask> = {}): WallTask => ({
  id: content, content, person: 0, priority: 4, due_date: TODAY, due_time: null, recurrence: null, completed_at: null, project: 0, labels: [], ...more,
})
const view = (tasks: WallTask[], people = ['Anna', 'Bob']): WallView => ({
  name: '', theme: 'auto', clock: 'auto', accent: null, timezone: 'Europe/Amsterdam', people, tasks, version: '', group_by: 'person', only: [], projects: [{ name: 'Home', color: 'teal' }, { name: 'Work', color: 'blue' }], label_colors: {},
})
const names = (tasks: WallTask[]) => tasks.map(({ content }) => content)

test('knows the time elsewhere', () => {
  const at = Date.UTC(2027, 0, 5, 23, 30)
  expect(momentIn('Europe/Amsterdam', at)).toEqual({ date: '2027-01-06', hour: 0, minute: 30 })
  expect(momentIn('America/New_York', at)).toEqual({ date: '2027-01-05', hour: 18, minute: 30 })
  expect(momentIn('Nowhere/Else', at).date).toMatch(/^2027-01-0/)
})

test('gives everyone a column', () => {
  const [anna, bob, anyone] = columns(view([
    task('Cook'), task('Dentist', { due_time: '09:00' }), task('Taxes', { due_date: '2027-01-02' }), task('Later', { due_date: '2027-01-06' }),
    task('Dishes', { completed_at: Date.UTC(2027, 0, 5, 10) }), task('Old', { completed_at: Date.UTC(2027, 0, 4, 10) }), task('Bins', { person: null }),
  ]), TODAY)
  expect([names(anna.overdue), names(anna.today), names(anna.done)]).toEqual([['Taxes'], ['Dentist', 'Cook'], ['Dishes']])
  expect([bob.name, bob.today]).toEqual(['Bob', []])
  expect(names(anyone.today)).toEqual(['Bins'])
})

test('leaves out who has nothing to do when there are many', () => {
  const people = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H']
  expect(columns(view([task('Cook', { person: 5 })], people), TODAY).map(({ name }) => name)).toEqual(['F'])
  expect(columns(view([], people), TODAY)).toHaveLength(1)
  expect(columns(view(people.map((_, person) => task('x', { person })), people), TODAY)).toHaveLength(6)
})

test('moves on at midnight', () => {
  const data = view([task('Cook'), task('Bake', { due_date: '2027-01-06' })])
  expect(coming(data, TODAY).map(({ date, tasks }) => [date, names(tasks)])).toEqual([['2027-01-06', ['Bake']]])
  const [anna] = columns(data, '2027-01-06')
  expect([names(anna.overdue), names(anna.today)]).toEqual([['Cook'], ['Bake']])
  expect(coming(data, '2027-01-06')).toEqual([])
})

test('describes', () => {
  expect(['2027-01-04', '2027-01-02', '2026-12-10', '2025-01-01'].map((date) => late(date, TODAY))).toEqual(['yesterday', '3 days ago', '3 weeks ago', 'a while ago'])
  expect([isDark('auto', 21), isDark('auto', 6), isDark('auto', 7), isDark('dark', 12), isDark('light', 23)]).toEqual([true, true, false, true, false])
})

test('shows flexible chores when it is a good time, never as overdue', () => {
  const recurrence = 'FREQ=WEEKLY;INTERVAL=4;FLEX=1'
  const data = view([task('Oven', { due_date: '2026-12-20', recurrence }), task('Fridge', { due_date: '2027-01-08', recurrence }), task('Windows', { due_date: '2027-01-30', recurrence }), task('Cook')])
  const [anna] = columns(data, TODAY)
  expect([names(anna.overdue), names(anna.today)]).toEqual([[], ['Cook', 'Oven', 'Fridge']])
  expect(coming(data, TODAY)).toEqual([])
})

test('groups by something else', () => {
  const tasks = [task('Cook', { labels: ['kitchen', 'fun'], priority: 1 }), task('Report', { project: 1, person: 1 }), task('Old', { project: 1, due_date: '2027-01-02' })]
  const by = (group_by: WallView['group_by'], most?: number) => columns({ ...view(tasks), group_by }, TODAY, most).map(({ name, today, overdue }) => [name, ...names(overdue), ...names(today)])
  expect(by('project')).toEqual([['Home', 'Cook'], ['Work', 'Old', 'Report']])
  expect(by('label')).toEqual([['fun', 'Cook'], ['kitchen', 'Cook'], ['No label', 'Old', 'Report']])
  expect(by('priority')).toEqual([['Urgent', 'Cook'], ['No priority', 'Old', 'Report']])
  expect(by('none')).toEqual([['Today', 'Old', 'Cook', 'Report']])
  // What doesn't fit is still there, once.
  expect(by('label', 2)).toEqual([['fun', 'Cook'], ['Other', 'Old', 'Report']])
  expect(columns({ ...view([]), group_by: 'project' }, TODAY).map(({ name }) => name)).toEqual(['Today'])
})

test('gives more space to who has more to do', () => {
  const [anna, bob, eve] = columns(view([task('Cook'), task('Bake'), task('Mow', { person: 1 })], ['Anna', 'Bob', 'Eve']), TODAY)
  expect(width(anna)).toBeGreaterThan(width(bob))
  expect(width(bob)).toBeGreaterThan(width(eve))
})

test('takes the time apart', () => {
  expect(['9:41 PM', '9:41 p.m.', '21:41', '21.41'].map(splitTime)).toEqual([['9:41', 'PM'], ['9:41', 'p.m.'], ['21:41', ''], ['21.41', '']])
})
