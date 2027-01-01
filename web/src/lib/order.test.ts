import { expect, test } from 'vitest'
import { withHidden } from './order'

const task = (id: string, position: number, more = {}) => ({ id, position, project_id: 'p', section_id: null as string | null, parent_id: null, ...more })

test('tasks that are not on the page keep their place', () => {
  const tasks = [task('c', 43), task('a', 41), task('hidden', 42), task('first', 40), task('also', 42.5), task('elsewhere', 42, { section_id: 's' }), task('below', 42, { parent_id: 'a' })]
  expect(withHidden(['c', 'a'], tasks)).toEqual(['first', 'c', 'a', 'hidden', 'also'])
  expect(withHidden(['a', 'c'], tasks.filter(({ id }) => ['a', 'c'].includes(id)))).toEqual(['a', 'c'])
  expect(withHidden(['gone'], tasks)).toEqual(['gone'])
})

test('what moves to another section leaves its old one alone', () => {
  const tasks = [task('moved', 1), task('left', 2), task('a', 3, { section_id: 's' }), task('waits', 4, { section_id: 's' }), task('b', 5, { section_id: 's' })]
  expect(withHidden(['moved', 'a', 'b'], tasks, { task_id: 'moved', section_id: 's' })).toEqual(['moved', 'a', 'waits', 'b'])
})
