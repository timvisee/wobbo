import { expect, test } from 'vitest'
import { replay } from './replay'
import type { Change } from './local'
import type { Data, Task } from './types'

const make = () => ({
  user: { id: 'anna' },
  projects: [{ id: 'inbox', is_inbox: true }],
  tasks: [
    { id: 'a', content: 'Paint', parent_id: null, due_date: null, recurrence: null, completed_at: null, position: 1 },
    { id: 'b', content: 'Buy paint', parent_id: 'a', due_date: null, recurrence: null, completed_at: null, position: 2 },
    { id: 'c', content: 'Water plants', parent_id: null, due_date: '2026-03-02', recurrence: 'FREQ=DAILY', completed_at: null, position: 3 },
  ],
}) as unknown as Data
const change = (method: string, path: string, body?: unknown): Change => ({ user: 'anna', method, path, body, at: 5 })
const after = (...changes: Change[]) => {
  const data = make()
  replay(data, changes)
  // Again, as it may have been included.
  const once = structuredClone(data)
  replay(data, changes)
  expect(data).toEqual(once)
  return Object.fromEntries(data.tasks.map((task) => [task.id, task])) as Record<string, Task>
}

test('makes changes again, but never twice', () => {
  expect(after(change('POST', '/tasks', { id: 'd', content: 'New' })).d).toMatchObject({ content: 'New', project_id: 'inbox', position: 4, labels: [] })
  expect(after(change('PATCH', '/tasks/a', { content: 'Paint fence' })).a.content).toBe('Paint fence')
  expect(Object.keys(after(change('DELETE', '/tasks/a')))).toEqual(['c'])
  const done = change('POST', '/tasks/a/complete', { today: '2026-03-02', due_date: null })
  expect(after(done)).toMatchObject({ a: { completed_at: 5 }, b: { completed_at: 5 }, c: { completed_at: null } })
  const repeats = change('POST', '/tasks/c/complete', { today: '2026-03-02', due_date: '2026-03-02' })
  expect(after(repeats).c).toMatchObject({ due_date: '2026-03-03', completed_at: null })
})

test('leaves alone what it does not know', () => {
  const tasks = after(change('POST', '/tasks/gone/complete', {}), change('PATCH', '/projects/inbox', { name: 'x' }), change('POST', '/tasks/a/move', {}))
  expect(Object.values(tasks)).toEqual(make().tasks)
})
