import { expect, test } from 'vitest'
import { merge, plain, same } from './merge'

const task = (id: string, content = id, labels: string[] = []) => ({ id, content, labels })
const merged = (now: object, next: object) => {
  const target = structuredClone(now)
  const before = { ...target } as any
  const items = [...(before.tasks ?? [])]
  merge(target, structuredClone(now), next)
  expect(target).toEqual(next)
  return { target: target as any, before, items }
}

test('compares values', () => {
  expect(same({ a: [1, { b: null }] }, { a: [1, { b: null }] })).toBe(true)
  for (const [a, b] of [[null, {}], [[], {}], [{ a: undefined }, { b: undefined }], [[1], [1, 2]], ['1', 1]]) expect(same(a, b)).toBe(false)
})

test('copies', () => {
  const data = { a: [1, { b: null, c: 'x' }], d: {} }
  expect(plain(data)).toEqual(data)
  expect(plain(data).a[1]).not.toBe(data.a[1])
})

test('leaves what stayed the same alone', () => {
  const { target, before, items } = merged({ tasks: [task('a'), task('b')], user: { id: 1 } }, { tasks: [task('a'), task('b', 'new', ['x'])], user: { id: 1 } })
  expect(target.tasks).toBe(before.tasks)
  expect(target.user).toBe(before.user)
  expect(target.tasks).toEqual(items)
  expect(target.tasks[1]).toBe(items[1])
})

test('adds, removes and moves', () => {
  const { target, items } = merged({ tasks: [task('a'), task('b'), task('c')] }, { tasks: [task('c', 'changed'), task('a'), task('d')] })
  expect(target.tasks[0]).toBe(items[2])
  expect(target.tasks[1]).toBe(items[0])
})

test('copes with other shapes', () => {
  merged({ tasks: [{ ...task('a'), old: 1 }] }, { tasks: [task('a')] })
  merged({ tasks: [] }, { tasks: [task('a')] })
  merged({ tasks: [task('a')] }, { tasks: [] })
  merged({ labels: [{ name: 'a', color: 'x' }] }, { labels: [{ name: 'a', color: 'y' }, { name: 'b' }] })
  merged({}, { tasks: [task('a')], server: { name: 'x' } })
})

test('copies only what differs from an earlier copy', () => {
  const known = { tasks: [task('a'), task('b', 'b', ['x']), task('c')], user: null, more: {} }
  expect(plain(structuredClone(known), known)).toBe(known)
  const now = structuredClone(known)
  now.tasks[1].labels.push('y')
  const copy = plain(now, known)
  expect(copy).toEqual(now)
  expect(copy.tasks[1]).not.toBe(now.tasks[1])
  expect(copy.tasks[1].labels).not.toBe(now.tasks[1].labels)
  expect(copy.tasks[0]).toBe(known.tasks[0])
  expect(known.tasks[1].labels).toEqual(['x'])
  // Whatever was there before, the outcome is the same.
  const values = [null, 1, 'x', [], {}, [1], [1, 2], [undefined], { a: 1 }, { b: 1 }, { a: undefined }, { a: [1] }, { a: 1, b: 2 }]
  for (const value of values) for (const before of [undefined, ...values]) expect(plain(value, before)).toStrictEqual(value)
})
