import { expect, test } from 'vitest'
import { ago, changed, describe as sentence, grouped, merge, who, type Changes, type Entry } from './activity'

const context = { today: '2027-01-05', me: 'a', projectName: (id: string) => ({ home: 'Home' })[id] }
const none = { due_date: null, due_time: null, recurrence: null }
const on = (due_date: string, due_time: string | null = null, recurrence: string | null = null) => ({ due_date, due_time, recurrence })
const entry = (kind: string, changes: Changes = {}): Entry => ({ id: '1', project_id: 'p', task_id: 't', user: { id: 'b', name: 'Ben' }, at: 0, kind, content: 'Paint', changes, task: 'open' })

test.each<[Changes, string[]]>([
  [{ content: { from: 'A', to: 'B' } }, ['renamed it from “A” to “B”']],
  [{ due: { from: none, to: on('2027-01-06') } }, ['scheduled it for tomorrow']],
  [{ due: { from: on('2027-01-06'), to: on('2027-01-08') } }, ['moved it to Friday']],
  [{ due: { from: on('2027-01-06', null, 'FREQ=DAILY'), to: none } }, ['removed its date']],
  [{ due: { from: on('2027-01-06'), to: on('2027-01-06', null, 'FREQ=DAILY') } }, ['made it repeat every day']],
  [{ due: { from: on('2027-01-06', null, 'FREQ=DAILY'), to: on('2027-01-06') } }, ['stopped it from repeating']],
  [{ priority: { from: 4, to: 1 } }, ['set its priority to urgent']],
  [{ priority: { from: 1, to: 4 } }, ['removed its priority']],
  [{ assignee: { from: null, to: { id: 'a', name: 'Anna' } } }, ['assigned it to you']],
  [{ labels: { from: ['x', 'y'], to: ['y', 'z'] } }, ['added @z', 'removed @x']],
  [{ section: { from: null, to: 'Later' }, description: true }, ['moved it to the section “Later”', 'changed its description']],
  [{ parent: { from: 'A', to: null } }, ['made it a task of its own']],
])('%j', (changes, expected) => {
  expect(changed(changes, context)).toEqual(expected)
})

test('sentences', () => {
  const due = { from: on('2027-01-05'), to: on('2027-01-08') }
  expect(sentence(entry('completed'), context)).toBe('completed it')
  expect(sentence(entry('completed', { due }), context)).toBe('completed it, next on Friday')
  expect(sentence(entry('completed', { due: { ...due, to: on('2027-01-06') }, assignee: { from: null, to: { id: 'c', name: 'Cleo' } } }), context)).toBe('completed it, next tomorrow, Cleo’s turn')
  expect(sentence(entry('completed', { due: { from: on('2027-01-05'), to: none } }), context)).toBe('completed it')
  expect(sentence(entry('moved_here', { project_id: 'home' }), context)).toBe('moved it here from Home')
  expect(sentence(entry('moved_away', { project_id: null }), context)).toBe('moved it to another project')
  expect(sentence(entry('summary', { count: 60, what: 'added' }), context)).toBe('added 60 tasks')
  expect(sentence(entry('changed', { priority: { from: 4, to: 2 }, description: true }), context)).toBe('set its priority to high and changed its description')
  // From a newer server.
  expect(sentence(entry('polished'), context)).toBe('changed it')
  expect(who(entry('added'), 'b')).toBe('You')
  expect(who({ ...entry('added'), user: null })).toBe('Someone')
  expect(who({ ...entry('added'), user: { id: null, name: 'Sam (guest)' } }, 'a')).toBe('Sam (guest)')
})

test('how long ago', () => {
  const now = new Date(2027, 0, 5, 15).getTime()
  const minute = 60_000
  expect(ago(now + minute, now, '2027-01-05')).toBe('just now')
  expect(ago(now - 5 * minute, now, '2027-01-05')).toBe('5 minutes ago')
  expect(ago(now - 180 * minute, now, '2027-01-05')).toBe('3 hours ago')
  expect(ago(now - 24 * 60 * minute, now, '2027-01-05')).toBe('yesterday')
})

test('keeps older pages when loading the latest again', () => {
  const page = (ids: string, next: string | null) => ({ items: [...ids].map((id) => ({ ...entry('added'), id })), next_cursor: next })
  const ids = (loaded: { items: Entry[] }) => loaded.items.map(({ id }) => id).join('')
  const older = page('edcba', 'x')
  expect(ids(merge(older, page('fed', 'd')))).toBe('fedcba')
  expect(merge(older, page('fed', 'd')).next_cursor).toBe('x')
  expect(ids(merge(older, page('ihg', 'g')))).toBe('ihg')
  expect(ids(merge(older, page('', null)))).toBe('')
})

test('groups what someone did many times in a row', () => {
  const made = (id: number, kind: string, changes: Changes = {}): Entry => ({ ...entry(kind, changes), id: `${id}`, task_id: `t${id}`, at: 1_000_000_000 - id * 60_000 })
  const texts = (entries: Entry[]) => grouped(entries, context).map(({ text, entries }) => [text, entries.length])
  const move = { due: { from: on('2027-01-02'), to: on('2027-01-05') } }
  const due = { from: on('2027-01-05'), to: on('2027-01-08') }
  expect(texts([1, 2, 3, 4].map((id) => made(id, 'added')))).toEqual([['added 4 tasks', 4]])
  // Not for just a few.
  expect(texts([1, 2, 3].map((id) => made(id, 'added')))).toEqual([['added it', 1], ['added it', 1], ['added it', 1]])
  expect(texts([1, 2, 3, 4].map((id) => made(id, 'changed', move)))).toEqual([['moved 4 tasks to today', 4]])
  expect(texts([made(1, 'changed', { due }), ...[2, 3, 4].map((id) => made(id, 'changed', move))])).toEqual([['moved 4 tasks to another day', 4]])
  expect(texts([made(1, 'completed', { due }), ...[2, 3, 4].map((id) => made(id, 'completed'))])).toEqual([['completed 4 tasks', 4]])
  // These say something about the task itself.
  expect(texts([1, 2, 3, 4].map((id) => made(id, 'changed', { ...move, priority: { from: 4, to: 1 } })))).toHaveLength(4)
  expect(texts([1, 2, 3, 4].map((id) => made(id, 'commented')))).toHaveLength(4)
  // Someone else, another project, or a lot later.
  const added = [1, 2, 3, 4].map((id) => made(id, 'added'))
  expect(texts(added.with(1, { ...added[1], user: null }))).toHaveLength(4)
  expect(texts(added.with(3, { ...added[3], project_id: 'q' }))).toHaveLength(4)
  expect(texts(added.with(3, { ...added[3], at: 0 }))).toHaveLength(4)
})
