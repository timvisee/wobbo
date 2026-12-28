import { describe, expect, test } from 'vitest'
import { addMonths, describeRule, formatDate } from './dates'
import { parse, type Context } from './quickadd'

const context: Context = {
  today: '2026-01-07', // A Wednesday.
  now: '12:00',
  projectId: 'inbox',
  projects: [
    { id: 'home', name: 'Home' },
    { id: 'garden', name: 'Home garden' },
  ],
  sections: [{ id: 'doing', name: 'In progress', project_id: 'home' }],
  people: (id) => (id === 'home' ? [{ id: 'anna', name: 'Anna Smith', email: 'a@example.com' }] : []),
}

describe('dates', () => {
  test.each([
    ['today', '2026-01-07'],
    ['TOMORROW', '2026-01-08'],
    ['friday', '2026-01-09'],
    ['on fri', '2026-01-09'],
    ['wednesday', '2026-01-14'],
    ['next friday', '2026-01-16'],
    ['next week', '2026-01-12'],
    ['weekend', '2026-01-10'],
    ['in 3 days', '2026-01-10'],
    ['in a month', '2026-02-07'],
    ['5 feb', '2026-02-05'],
    ['january 5th', '2027-01-05'],
    ['mar 1, 2028', '2028-03-01'],
    ['2026-3-9', '2026-03-09'],
    ['feb 29', '2028-02-29'],
  ])('%s', (text, due_date) => {
    expect(parse(`Call mom ${text}`, context)).toMatchObject({ content: 'Call mom', due_date })
  })

  test.each([
    ['at 5pm', '17:00', '2026-01-07'],
    ['5:30 pm', '17:30', '2026-01-07'],
    ['17:05', '17:05', '2026-01-07'],
    ['12am', '00:00', '2026-01-08'],
    ['at 9', '09:00', '2026-01-08'],
    ['friday 9:15', '09:15', '2026-01-09'],
  ])('%s', (text, due_time, due_date) => {
    expect(parse(`Call ${text}`, context)).toMatchObject({ content: 'Call', due_time, due_date })
  })
})

describe('repeats', () => {
  test.each([
    ['every day', 'FREQ=DAILY', '2026-01-07'],
    ['every 3 days', 'FREQ=DAILY;INTERVAL=3', '2026-01-07'],
    ['every! other week', 'FREQ=WEEKLY;INTERVAL=2;FROM=DONE', '2026-01-07'],
    ['every monday', 'FREQ=WEEKLY;BYDAY=MO', '2026-01-12'],
    ['every other mon', 'FREQ=WEEKLY;INTERVAL=2;BYDAY=MO', '2026-01-12'],
    ['every thu, mon and fri', 'FREQ=WEEKLY;BYDAY=MO,TH,FR', '2026-01-08'],
    ['every 2 weeks on tue', 'FREQ=WEEKLY;INTERVAL=2;BYDAY=TU', '2026-01-13'],
    ['every weekday', 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR', '2026-01-07'],
    ['every month', 'FREQ=MONTHLY;BYMONTHDAY=7', '2026-01-07'],
    ['every 1st', 'FREQ=MONTHLY;BYMONTHDAY=1', '2026-02-01'],
    ['every month on the 15th', 'FREQ=MONTHLY;BYMONTHDAY=15', '2026-01-15'],
    ['every last day of the month', 'FREQ=MONTHLY;BYMONTHDAY=-1', '2026-01-31'],
    ['every 5 jan', 'FREQ=YEARLY', '2027-01-05'],
  ])('%s', (text, recurrence, due_date) => {
    expect(parse(`Clean ${text}`, context)).toMatchObject({ content: 'Clean', recurrence, due_date })
  })

  test('starts on an explicit date', () => {
    expect(parse('Clean every week from feb 1 at 8:00', context)).toMatchObject({
      content: 'Clean',
      recurrence: 'FREQ=WEEKLY',
      due_date: '2026-02-01',
      due_time: '08:00',
    })
  })

  test('descriptions can be parsed back', () => {
    for (const rule of [
      'FREQ=DAILY',
      'FREQ=DAILY;INTERVAL=3;FROM=DONE',
      'FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH',
      'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR',
      'FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=31',
      'FREQ=MONTHLY;BYMONTHDAY=-1',
    ]) {
      expect(parse(describeRule(rule), context).recurrence).toBe(rule)
    }
  })
})

test('everything at once', () => {
  expect(parse('Pay rent every 1st 9:00 #Home /in progress @money @bank p1 +anna', context)).toMatchObject({
    content: 'Pay rent',
    recurrence: 'FREQ=MONTHLY;BYMONTHDAY=1',
    due_time: '09:00',
    priority: 1,
    project_id: 'home',
    section_id: 'doing',
    assignee_id: 'anna',
    labels: ['money', 'bank'],
  })
})

test('picks the longest project name', () => {
  expect(parse('Weed #home garden tomorrow', context)).toMatchObject({ content: 'Weed', project_id: 'garden' })
})

test('leaves ordinary text alone', () => {
  for (const text of [
    'Read chapter 5',
    'Email bob@example.com about C#',
    'Ask #nobody about p5',
    'Todayish monkeys may march',
    'Watch https://example.com/#home',
    'Buy 2 apples at Lidl',
    'every 0 days',
  ]) {
    const parsed = parse(text, context)
    expect(parsed.content).toBe(text)
    expect(parsed.matches).toEqual([])
  }
})

test('ignores what the user dismissed', () => {
  const parsed = parse('Plan friday party tomorrow', { ...context, ignored: ['friday'] })
  expect(parsed).toMatchObject({ content: 'Plan friday party', due_date: '2026-01-08' })
})

test('date helpers', () => {
  expect(addMonths('2026-01-31', 1)).toBe('2026-02-28')
  expect(addMonths('2026-01-31', -2)).toBe('2025-11-30')
  expect(formatDate('2026-01-09', '2026-01-07')).toBe('Friday')
})
