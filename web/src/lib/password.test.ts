import { expect, test } from 'vitest'
import examples from '../../../tests/passwords.json'
import { passwordProblem } from './password'

test.each(examples)('password %s', (password, expected) => {
  expect(passwordProblem(password!, ['Anna Smith', 'anna@example.com'])).toBe(expected)
})
