import { describe, expect, test } from 'vitest'
import type { Task } from './types'
import { changesOf, complete, groupTasks, isForOther, type Group } from './views'
import { formatWait, movedAlong, waitable } from './waiting'

const today = '2026-01-07' // A Wednesday.
const task = (id: string, details: Partial<Task> = {}): Task => ({
  id, content: id, description: '', project_id: 'p', section_id: null, parent_id: null, priority: 4, due_date: null, due_time: null, recurrence: null,
  assignee_id: null, created_by: null, position: 0, completed_at: null, created_at: 0, wait_until: null, waits_for: null, labels: [], turns: [], last_done_at: null, guest_name: null, comment_count: 0, ...details,
})

describe('waiting', () => {
  const name = (id: string) => ({ a: 'Buy paint', hidden: null })[id]
  test.each([
    [{ wait_until: '2026-01-09', waits_for: null }, 'until Friday'],
    [{ wait_until: null, waits_for: 'a' }, 'until “Buy paint” is done'],
    [{ wait_until: '2026-01-08', waits_for: 'a' }, 'until tomorrow and until “Buy paint” is done'],
    [{ wait_until: null, waits_for: 'hidden' }, 'until a task in another project is done'],
    [{ wait_until: today, waits_for: 'gone' }, ''],
  ])('%o', (wait, text) => expect(formatWait(wait, today, name)).toBe(text))

  // The server does the same, see `moved_along`.
  test.each([
    ['2027-04-01', '2027-04-30', '2028-04-30', '2028-04-01'],
    ['2027-04-30', '2027-04-30', '2027-05-01', '2027-05-01'],
    ['2027-05-01', '2027-04-30', '2027-05-30', null],
    [null, '2027-04-30', '2027-05-30', null],
  ])('%s with date %s, next %s', (wait, due, next, expected) => expect(movedAlong(wait, due, next)).toBe(expected))

  test('never in circles', () => {
    const tasks = [
      task('top'), task('child', { parent_id: 'top' }), task('grandchild', { parent_id: 'child' }), task('after', { waits_for: 'child' }), task('later', { waits_for: 'after' }),
      task('free'), task('done', { completed_at: 1 }), task('elsewhere', { project_id: 'q' }),
    ]
    const ids = (id: string) => tasks.filter(waitable(tasks, tasks.find((task) => task.id === id)!)).map((task) => task.id).join()
    expect(ids('child')).toBe('free,elsewhere')
    expect(ids('top')).toBe('free,elsewhere')
    expect(ids('free')).toBe('top,child,grandchild,after,later,elsewhere')
  })
})

describe('views', () => {
  test('only changes are stored', () => {
    expect(complete('project')).toEqual({ sort: 'manual', group: 'section', waiting: false, completed: false, others: true })
    const view = complete('project', { sort: 'name', waiting: true })
    expect(changesOf('project', view)).toEqual({ sort: 'name', waiting: true })
    expect(changesOf('project', complete('project', {}))).toEqual({})
    // Options of another version, or another page.
    expect(complete('today', { sort: 'manual', group: 'nonsense' as Group })).toMatchObject({ sort: 'date', group: 'date' })
  })

  const tasks = [
    task('late', { due_date: '2026-01-01', priority: 1 }), task('now', { due_date: today, labels: ['b', 'a'] }), task('soon', { due_date: '2026-01-14', assignee_id: 'anna' }),
    task('far', { due_date: '2026-01-15', labels: ['a'] }), task('never'),
  ]
  const names = { today, people: [{ id: 'anna', name: 'Anna', email: '' }, { id: 'ben', name: 'Ben', email: '' }], projects: [{ id: 'p', name: 'Home' }, { id: 'q', name: 'Work' }], priorities: ['', 'Urgent', 'High', 'Medium', 'No priority'] }
  test.each<[Group, string]>([
    ['none', ':late+now+soon+far+never'],
    ['date', 'Overdue:late Today:now Next 7 days:soon Later:far No date:never'],
    ['priority', 'Urgent:late No priority:now+soon+far+never'],
    ['person', 'Anna:soon Nobody:late+now+far+never'],
    ['label', '@a:now+far @b:now No label:late+soon+never'],
    ['project', 'Home:late+now+soon+far+never'],
  ])('by %s', (by, expected) => {
    expect(groupTasks(tasks, by, names).map(({ title, tasks }) => `${title}:${tasks.map(({ id }) => id).join('+')}`).join(' ')).toBe(expected)
  })
  test('a board shows where tasks can go', () => {
    expect(groupTasks([], 'date', names, true).map(({ title }) => title)).toEqual(['Today', 'Tomorrow', 'No date'])
    expect(groupTasks([], 'person', names, true).map(({ title }) => title)).toEqual(['Anna', 'Ben', 'Nobody'])
  })
})

test('tasks of others can be left out', () => {
  expect(changesOf('today', complete('today', { others: true }))).toEqual({ others: true })
  expect(changesOf('today', complete('today', { others: false }))).toEqual({})
  expect(isForOther({ assignee_id: 'ben' }, 'anna')).toBe(true)
  expect(isForOther({ assignee_id: 'anna' }, 'anna')).toBe(false)
  // It's for everyone.
  expect(isForOther({ assignee_id: null }, 'anna')).toBe(false)
})
