import { expect, test } from 'vitest'
import cases from '../../../tests/recurrence.json'
import { nextOccurrence, ruleAfter } from './recurrence'

test.each(cases as [string, string, string, string | null][])('%s from %s on %s', (rule, due, today, expected) => {
  expect(nextOccurrence(rule, due, today)).toBe(expected)
})

// The server does the same, see `day_to_keep`.
test.each([
  ['FREQ=MONTHLY', '2027-01-31', '2027-02-28', 'FREQ=MONTHLY;BYMONTHDAY=31'],
  ['FREQ=YEARLY', '2024-02-29', '2025-02-28', 'FREQ=YEARLY;BYMONTHDAY=29'],
  ['FREQ=MONTHLY', '2027-01-28', '2027-02-28', 'FREQ=MONTHLY'],
  ['FREQ=MONTHLY;BYMONTHDAY=-1', '2027-01-31', '2027-02-28', 'FREQ=MONTHLY;BYMONTHDAY=-1'],
  ['FREQ=MONTHLY;FROM=DONE', '2027-01-31', '2027-02-28', 'FREQ=MONTHLY;FROM=DONE'],
  ['FREQ=WEEKLY', '2027-01-31', '2027-02-07', 'FREQ=WEEKLY'],
])('%s from %s to %s goes on as %s', (rule, due, next, expected) => expect(ruleAfter(rule, due, next)).toBe(expected))
