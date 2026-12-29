import { expect, test } from 'vitest'
import { formatting } from './dates'
import { describeDue, dueBetween, minuteAfter } from './due'
import type { Task } from './types'

test('looks ahead by minutes and days', () => {
  const at = new Date(2026, 11, 31, 23, 30).getTime()
  expect(minuteAfter(at, 0)).toBe('2026-12-31T23:30')
  expect(minuteAfter(at, 60)).toBe('2027-01-01T00:30')
  expect(minuteAfter(at, 1440)).toBe('2027-01-01T23:30')
})

test('says when a task is due', () => {
  formatting.hour12 = false
  const describe = (date: string) => describeDue(date, '21:05', '2026-12-31')
  expect(describe('2026-12-31')).toBe('21:05')
  expect(describe('2027-01-01')).toBe('Tomorrow at 21:05')
  expect(describe('2027-01-04')).toMatch(/^Monday.* at 21:05$/)
})

test('finds what is due, for the user or nobody', () => {
  const task = (id: string, due_time: string | null, assignee_id: string | null = null) => ({ id, due_date: '2026-12-31', due_time, assignee_id }) as Task
  const tasks = [task('before', '09:00'), task('now', '09:01'), task('mine', '09:02', 'me'), task('other', '09:02', 'you'), task('after', '09:03'), task('all day', null)]
  expect(dueBetween(tasks, 'me', '2026-12-31T09:00', '2026-12-31T09:02').map(({ id }) => id)).toEqual(['now', 'mine'])
})
