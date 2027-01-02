import { expect, test } from 'vitest'
import { demoLink, readDemoLink, timeLeft } from './demo'

test('tells how long a demo stays', () => {
  const minutes = (count: number, short = false) => timeLeft(count * 60_000, 0, short)
  expect(minutes(24 * 60 - 1)).toBe('23 hours')
  expect(minutes(60)).toBe('1 hour')
  expect(minutes(59.9)).toBe('59 minutes')
  expect(minutes(0.5)).toBe('less than a minute')
  expect(minutes(-5)).toBe('less than a minute')
  expect(minutes(7 * 24 * 60)).toBe('7 days')
  expect([minutes(1439, true), minutes(12, true), minutes(0, true)]).toEqual(['23h', '12m', '<1m'])
})

test('opens a demo with a link', () => {
  const given = { email: 'sunny.otter+1@example.com', code: 'K7PM-2XQ9' }
  expect(readDemoLink(new URL(demoLink('https://demo.test', given.email, given.code)).hash)).toEqual(given)
  for (const hash of ['', '#password', '#demo=someone@example.com']) expect(readDemoLink(hash)).toBeUndefined()
})
