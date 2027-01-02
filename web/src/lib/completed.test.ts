import { expect, test } from 'vitest'
import { completedBy } from './stats'

test('counts what was completed without a connection', () => {
  const change = (path: string, at: number, body?: unknown) => ({ path, at, body })
  expect(completedBy([
    change('/tasks/a/complete', 1, { at: 5 }), change('/tasks/b/complete', 2), change('/tasks/a/complete', 3, { at: 7 }), change('/tasks/b', 4),
    // Of one that was done before.
    change('/tasks/c/reopen', 5), change('/tasks/a/reopen?due_date=2026-01-07', 6, { done: [] }),
  ])).toEqual([{ id: 'a', at: 5 }, { id: 'b', at: 2 }])
})
