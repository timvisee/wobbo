import { expect, test } from 'vitest'
import { describeMerge } from './doubles'

test('tells what merging does', () => {
  expect(describeMerge({ moved: 0, same: 0, left: 0, comments: 0 }, 'Anna')).toBe('Your project then goes to the archive, so nothing is lost.')
  expect(describeMerge({ moved: 1, same: 1, left: 1, comments: 0 }, 'Anna')).toBe('1 task that is only in yours will move there, where everyone in it can see it. 1 task is in both. Where these differ, the one of Anna stays. 1 task isn’t in the other anymore and stays in yours. Your project then goes to the archive, so nothing is lost.')
  expect(describeMerge({ moved: 3, same: 2, left: 0, comments: 1 }, 'Anna')).toContain('3 tasks and 1 comment that are only in yours will move there, where everyone in it can see them. 2 tasks are in both.')
})
