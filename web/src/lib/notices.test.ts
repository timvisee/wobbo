import { expect, test } from 'vitest'
import { describeNotice, groupNotices, without, type Notice } from './notices'

const notice = (id: string, more: Partial<Notice> = {}): Notice =>
  ({ id, kind: 'assigned', task_id: id, project_id: 'p', name: id, actor_id: 'a', actor: 'Anna', body: '', due: null, at: 1000, read_at: null, ...more })

test('puts many tasks that someone assigned together', () => {
  const read = ({ read_at }: Notice) => read_at !== null
  const ids = (items: Notice[]) => groupNotices(items, read).map((group) => group.ids.join(''))
  const many = ['a', 'b', 'c', 'd'].map((id) => notice(id))
  expect(ids(many)).toEqual(['abcd'])
  expect(ids(many.slice(1))).toEqual(['b', 'c', 'd'])
  expect(ids([...many, notice('e', { actor_id: 'b' }), notice('f', { kind: 'turn' }), notice('g', { read_at: 1 })])).toEqual(['abcd', 'e', 'f', 'g'])
})

test('describes notifications', () => {
  const text = (more: Partial<Notice>) => describeNotice(notice('a', more), '2026-12-30')
  expect(text({})).toBe('Anna assigned this to you')
  expect(text({ kind: 'added' })).toBe('Anna added you to this project')
  expect(text({ kind: 'owner' })).toBe('Anna made you the owner of this project')
  expect(text({ kind: 'comment', body: 'Nice' })).toBe('Anna: Nice')
  expect(text({ kind: 'comment', body: 'I called **two** of [them](https://a.example)' })).toBe('Anna: I called two of them')
  expect(text({ kind: 'due', due: '2026-12-30T14:00' })).toMatch(/^Due at /)
  expect(text({ kind: 'due', due: '2026-12-29T14:00' })).toMatch(/^Due yesterday at /)
})

test('reads one of several about the same', () => {
  expect(without(['a', 'b', 'a'], ['a', 'c'])).toEqual(['b', 'a'])
})
