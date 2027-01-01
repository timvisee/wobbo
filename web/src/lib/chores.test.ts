import { expect, test } from 'vitest'
import { ago, byRipeness, describeRipeness, flexibleRule, isGoodTime, isOverdue, nextTurn, ripeness, strictRule, turnsOf } from './chores'
import { addDays, describeRule } from './dates'
import { parse } from './quickadd'
import type { Task } from './types'

const today = '2026-01-20'
const flex = (due_date: string, rule = 'FREQ=WEEKLY;INTERVAL=2') => ({ due_date, due_time: null, recurrence: `${rule};FLEX=1`, last_done_at: null }) as Task

test.each([
  // Two weeks, with four days of slack.
  ['2026-02-03', 'early'],
  ['2026-01-25', 'early'],
  ['2026-01-24', 'good'],
  ['2026-01-20', 'good'],
  ['2026-01-16', 'good'],
  ['2026-01-15', 'late'],
])('due %s is %s', (due, phase) => {
  const task = flex(due)
  expect(ripeness(task, today)!.phase).toBe(phase)
  expect(isGoodTime(task, today)).toBe(phase !== 'early')
  expect(isOverdue(task, today)).toBe(false)
})

test('fills up over time', () => {
  const levels = ['2026-02-03', '2026-01-25', '2026-01-20', '2026-01-01'].map((due) => ripeness(flex(due), today)!.level)
  expect(levels[0]).toBe(0)
  expect(levels).toEqual([...levels].sort())
  expect(levels.at(-1)).toBe(1)
})

test('what comes back every day waits for the next day', () => {
  const next = (due: string) => ripeness(flex(due, 'FREQ=DAILY'), today)!.phase
  expect(next(addDays(today, 1))).toBe('early')
  expect(next(today)).toBe('good')
  expect(next(addDays(today, -1))).toBe('good')
})

test('has at least a day of slack', () => {
  expect(ripeness(flex('2026-01-21', 'FREQ=DAILY;INTERVAL=2'), today)!.phase).toBe('good')
})

test('only concerns flexible tasks', () => {
  const task = { ...flex('2026-01-19'), recurrence: 'FREQ=DAILY' }
  expect(ripeness(task, today)).toBeNull()
  expect(isOverdue(task, today)).toBe(true)
})

test('puts what waited longest for its rhythm first', () => {
  const yearly = flex('2026-01-10', 'FREQ=YEARLY')
  const daily = flex('2026-01-19', 'FREQ=DAILY;INTERVAL=2')
  expect([yearly, daily].sort(byRipeness(today))).toEqual([daily, yearly])
})

test('makes rules flexible and back', () => {
  expect(flexibleRule('FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=5;FROM=DONE')).toBe('FREQ=MONTHLY;INTERVAL=2;FLEX=1')
  expect(flexibleRule('FREQ=WEEKLY;BYDAY=MO')).toBe('FREQ=WEEKLY;FLEX=1')
  expect(flexibleRule('FREQ=WEEKLY;BYDAY=MO,TH')).toBeNull()
  expect(strictRule('FREQ=WEEKLY;INTERVAL=2;FLEX=1')).toBe('FREQ=WEEKLY;INTERVAL=2')
})

test('describes rules in words that are understood', () => {
  for (const rule of ['FREQ=DAILY;INTERVAL=3;FLEX=1', 'FREQ=WEEKLY;FLEX=1', 'FREQ=MONTHLY;INTERVAL=2;FLEX=1', 'FREQ=YEARLY;FLEX=1']) {
    expect(parse(describeRule(rule), { today }).recurrence).toBe(rule)
  }
})

test('says when it was last done', () => {
  const task = { ...flex('2026-01-20'), last_done_at: new Date(2026, 0, 8, 22).getTime() }
  expect(describeRipeness(task, today)).toBe('Good time, last done 12 days ago')
  expect(describeRipeness(flex('2026-02-03'), today)).toBe('Not done yet')
  expect(['2026-01-20', '2026-01-19', '2025-12-20', '2025-10-20', '2023-01-20'].map((date) => ago(date, today))).toEqual(['today', 'yesterday', '4 weeks ago', '3 months ago', '3 years ago'])
})

test('takes turns', () => {
  const members = ['a', 'b', 'c'].map((id) => ({ id, name: id, email: id }))
  const task = { turns: ['c', 'a', 'gone'], recurrence: 'FREQ=DAILY', assignee_id: 'c' }
  expect(turnsOf(task, members).map(({ id }) => id)).toEqual(['c', 'a'])
  expect(nextTurn(task, members)!.id).toBe('a')
  expect(nextTurn({ ...task, assignee_id: 'a' }, members)!.id).toBe('c')
  // Someone who doesn't take part did it for once.
  expect(nextTurn({ ...task, assignee_id: 'b' }, members)!.id).toBe('c')
  expect(nextTurn({ ...task, recurrence: null }, members)).toBeUndefined()
  const all = [...members, { ...members[0], id: 'd', disabled: true as const }, { ...members[0], id: 'e' }]
  expect(nextTurn({ ...task, turns: ['a', 'd', 'e'], assignee_id: 'd' }, all)!.id).toBe('e')
  expect(nextTurn({ ...task, turns: ['a', 'd', 'e'], assignee_id: 'a' }, all)!.id).toBe('e')
  expect(nextTurn({ ...task, turns: ['a', 'gone'] }, members)).toBeUndefined()
})
