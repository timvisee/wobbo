import { expect, test } from 'vitest'
import { toRestore } from './reopened'

test('completes again what was reopened along with a task', () => {
  const item = (id: string, parent_id: string | null, completed_at: number | null) => ({ id, parent_id, completed_at })
  const restore = (...items: ReturnType<typeof item>[]) => toRestore(items[0], (id) => items.find((other) => other.id === id)).map(({ id }) => id)
  expect(restore(item('a', null, 5))).toEqual(['a'])
  expect(restore(item('c', 'b', 5), item('b', 'a', 5), item('a', null, null))).toEqual(['b'])
  expect(restore(item('c', 'b', 3), item('b', 'a', 5), item('a', null, 5))).toEqual(['c', 'a'])
  // One that isn't known here.
  expect(restore(item('c', 'b', 3))).toEqual(['c'])
})
