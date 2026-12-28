import { expect, test } from 'vitest'
import cases from '../../../tests/recurrence.json'
import { nextOccurrence } from './recurrence'

test.each(cases as [string, string, string, string][])('%s from %s on %s', (rule, due, today, expected) => {
  expect(nextOccurrence(rule, due, today)).toBe(expected)
})
