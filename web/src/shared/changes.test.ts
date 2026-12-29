import { expect, test } from 'vitest'
import { type Change, type GuestTask, type View, applyChanges } from './changes'

const task = (id: string, more: Partial<GuestTask> = {}): GuestTask => ({
  id, section_id: null, parent_id: null, content: id, description: '', priority: 4, due_date: null, due_time: null, recurrence: null, labels: [], completed_at: null, guest_name: null, ...more,
})
const view = (...tasks: GuestTask[]): View => ({ title: '', can: { view: true, add: true, change: true, complete: true }, today: '2027-01-05', accent: null, sections: [], tasks })
const run = (before: View, ...changes: Change[]) => {
  const after = applyChanges(before, changes)
  // What is sent already may be part of what the server says.
  expect(applyChanges(after, changes)).toEqual(after)
  return after.tasks
}

test('adds and edits', () => {
  const add: Change = { kind: 'add', id: 'b', at: 1, guest_name: 'Sam', input: { content: 'Bread', due_date: '2027-01-06' } }
  expect(run(view(task('a')), add)[1]).toEqual(task('b', { content: 'Bread', due_date: '2027-01-06', guest_name: 'Sam' }))
  const [edited] = run(view(task('a', { due_date: '2027-01-06', due_time: '09:00' })), { kind: 'edit', id: 'a', input: { due_date: null } })
  expect(edited.due_time).toBe(null)
  // It's gone by now.
  expect(run(view(), { kind: 'edit', id: 'a', input: { content: 'b' } })).toEqual([])
})

test('checks off with subtasks, and back', () => {
  const before = view(task('a'), task('b', { parent_id: 'a' }), task('c', { parent_id: 'b', completed_at: 1 }))
  const complete: Change = { kind: 'complete', id: 'a', at: 5, due_date: null }
  expect(run(before, complete).map((t) => t.completed_at)).toEqual([5, 5, 1])
  const back = applyChanges(before, [complete, { kind: 'reopen', id: 'a', due_date: null }])
  expect(back.tasks.map((t) => t.completed_at)).toEqual([null, null, 1])
  // Taking that back doesn't move on to the next time.
  const done = view(task('a', { due_date: '2027-01-05', recurrence: 'FREQ=DAILY', completed_at: 5 }))
  const [again] = run(done, { kind: 'reopen', id: 'a', due_date: null }, { kind: 'complete', id: 'a', at: 5, due_date: '2027-01-05', again: true })
  expect(again).toEqual(done.tasks[0])
})

test('moves on recurring tasks once', () => {
  const before = view(task('a', { due_date: '2027-01-05', recurrence: 'FREQ=WEEKLY' }))
  const complete: Change = { kind: 'complete', id: 'a', at: 5, due_date: '2027-01-05' }
  expect(run(before, complete)[0].due_date).toBe('2027-01-12')
  expect(applyChanges(before, [complete, { kind: 'reopen', id: 'a', due_date: '2027-01-05' }]).tasks[0].due_date).toBe('2027-01-05')
})
