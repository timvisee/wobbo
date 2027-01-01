import { describe, expect, test } from 'vitest'
import docs from '../../../docs/dates.md?raw'
import cases from '../../../tests/quickadd.json'
import { addMonths, describeRule, formatDate } from './dates'
import { moveIgnored, parse, parseDate, recognized, reschedule, type Context } from './quickadd'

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

// The API recognizes the same, in quickadd.rs.
test.each(cases as [string, Record<string, unknown>][])('shared: %s', (text, expected) => {
  const { matches: _, refs: __, labels, ...rest } = parse(text, context)
  expect(JSON.parse(JSON.stringify({ ...rest, ...(labels.length && { labels }) }))).toEqual(expected)
})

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
    ['in 1000 days', '2028-10-03'],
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
    ['every 1000 days', 'FREQ=DAILY;INTERVAL=1000', '2026-01-07'],
    ['every 36500 days', 'FREQ=DAILY;INTERVAL=36500', '2026-01-07'],
    ['every 2 weeks on tue', 'FREQ=WEEKLY;INTERVAL=2;BYDAY=TU', '2026-01-13'],
    ['every weekday', 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR', '2026-01-07'],
    ['every month', 'FREQ=MONTHLY;BYMONTHDAY=7', '2026-01-07'],
    ['every 5th day', 'FREQ=MONTHLY;BYMONTHDAY=5', '2026-02-05'],
    ['every 8th day of the month', 'FREQ=MONTHLY;BYMONTHDAY=8', '2026-01-08'],
    ['every 1st', 'FREQ=MONTHLY;BYMONTHDAY=1', '2026-02-01'],
    ['every month on the 15th', 'FREQ=MONTHLY;BYMONTHDAY=15', '2026-01-15'],
    ['every last day of the month', 'FREQ=MONTHLY;BYMONTHDAY=-1', '2026-01-31'],
    ['every 5 jan', 'FREQ=YEARLY', '2027-01-05'],
    ['every 15th Apr', 'FREQ=YEARLY', '2026-04-15'],
    ['every 15 april', 'FREQ=YEARLY', '2026-04-15'],
    ['every 15th of April', 'FREQ=YEARLY', '2026-04-15'],
    ['every apr 15', 'FREQ=YEARLY', '2026-04-15'],
    ['every April 15th', 'FREQ=YEARLY', '2026-04-15'],
    ['every year on 15 April', 'FREQ=YEARLY', '2026-04-15'],
    ['every year on the 15th of april', 'FREQ=YEARLY', '2026-04-15'],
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

test('names with a letter that is two in lower case', () => {
  const projects = [{ id: 'work', name: 'İş' }]
  for (const text of ['Bel #İş', 'Bel #İş now']) {
    const { project_id, matches } = parse(text, { ...context, projects })
    expect([project_id, matches[0].text]).toEqual(['work', '#İş'])
  }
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
  const parsed = parse('Plan friday party tomorrow', { ...context, ignored: [{ start: 5, end: 11 }] })
  expect(parsed).toMatchObject({ content: 'Plan friday party', due_date: '2026-01-08' })
})

test('dismissing a word falls back to the one before', () => {
  const text = 'Call today every friday tomorrow at 9 today 17:00'
  const ignored: { start: number; end: number }[] = []
  const steps: string[] = []
  for (;;) {
    const { matches } = parse(text, { ...context, ignored })
    if (!matches.length) break
    steps.push(matches.map((match) => match.text).join(', '))
    // The last one each time, as a click does.
    ignored.push(matches.at(-1)!)
  }
  expect(steps).toEqual([
    'every friday, today, 17:00', 'every friday, at 9, today', 'every friday, tomorrow, at 9', 'every friday, tomorrow',
    'today, every friday', 'today',
  ])
})

describe('ignored words while typing', () => {
  /** The caret is at `|`, and the ignored words are between brackets. */
  const read = (marked: string) => {
    const ranges: { start: number; end: number }[] = []
    let text = ''
    let caret = 0
    for (const char of marked) {
      if (char === '[') ranges.push({ start: text.length, end: 0 })
      else if (char === ']') ranges.at(-1)!.end = text.length
      else if (char === '|') caret = text.length
      else text += char
    }
    return { text, ranges, caret }
  }
  test.each([
    ['Plan [friday] party', 'Plan the| [friday] party'],
    ['Plan [friday] party', 'Plan [friday] party tomorrow|'],
    ['Plan [friday] party', 'Plan| party'],
    ['Plan [friday] party', 'Plan [fri|day] party'],
    ['Plan [friay] party', 'Plan [frid|ay] party'],
    ['Plan [frida]', 'Plan [friday|]'],
    ['Plan [friday]', 'Plan [friday] |'],
    ['Plan [friday] party', 'Call tomorrow|'],
    // Which one of two equal words was added or removed.
    ['[today]', '[today] today|'],
    ['[today]', 'today| [today]'],
    ['today [today]', '|[today]'],
  ])('%s becomes %s', (from, to) => {
    const [before, after] = [read(from), read(to)]
    expect(moveIgnored(before.ranges, before.text, after.text, after.caret)).toEqual(after.ranges)
  })
})

test('date helpers', () => {
  expect(addMonths('2026-01-31', 1)).toBe('2026-02-28')
  expect(addMonths('2026-01-31', -2)).toBe('2025-11-30')
  expect(formatDate('2026-01-09', '2026-01-07')).toBe('Friday')
})

describe('editing a task', () => {
  const today = '2026-01-07' // A Wednesday.
  const none = { due_date: null, due_time: null, recurrence: null }
  const friday = { due_date: '2026-01-09', due_time: '09:00', recurrence: null }
  const weekly = { ...friday, recurrence: 'FREQ=WEEKLY;BYDAY=FR' }
  const edit = (current: typeof none | typeof friday | typeof weekly, text: string) =>
    reschedule(current, parse(text, { today, now: '08:00' }), today)

  test.each([
    [none, 'x every day', { due_date: today, due_time: null, recurrence: 'FREQ=DAILY' }],
    // Keeps what isn't mentioned.
    [friday, 'x every day', { ...friday, recurrence: 'FREQ=DAILY' }],
    [friday, 'x every monday', { due_date: '2026-01-12', due_time: '09:00', recurrence: 'FREQ=WEEKLY;BYDAY=MO' }],
    [friday, 'x every month', { ...friday, recurrence: 'FREQ=MONTHLY;BYMONTHDAY=9' }],
    [friday, 'x every 5 jan', { ...friday, due_date: '2027-01-05', recurrence: 'FREQ=YEARLY' }],
    [friday, 'x every year', { ...friday, recurrence: 'FREQ=YEARLY' }],
    [friday, 'x every 2 years', { ...friday, recurrence: 'FREQ=YEARLY;INTERVAL=2' }],
    [friday, 'x every quarter', { ...friday, recurrence: 'FREQ=MONTHLY;INTERVAL=3;BYMONTHDAY=9' }],
    [friday, 'x every 15th', { due_date: '2026-01-15', due_time: '09:00', recurrence: 'FREQ=MONTHLY;BYMONTHDAY=15' }],
    [friday, 'x every month on the 15th', { due_date: '2026-01-15', due_time: '09:00', recurrence: 'FREQ=MONTHLY;BYMONTHDAY=15' }],
    [friday, 'x at 17:00', { ...friday, due_time: '17:00' }],
    [weekly, 'x tomorrow', { ...weekly, due_date: '2026-01-08' }],
    [weekly, 'x p1', weekly],
    // Repeating something overdue starts today.
    [{ ...friday, due_date: '2026-01-02' }, 'x every day', { due_date: today, due_time: '09:00', recurrence: 'FREQ=DAILY' }],
    [{ ...friday, due_date: '2026-01-02' }, 'x at 17:00', { ...friday, due_date: '2026-01-02', due_time: '17:00' }],
  ])('%o with %s', (current, text, expected) => expect(edit(current, text)).toEqual(expected))

  test('leaves words alone that were there before', () => {
    const text = 'Plan friday party tomorrow p1'
    const ignored = recognized(text, { today })
    expect(parse(text, { today, ignored }).matches).toEqual([])
    expect(parse(`${text} every day`, { today, ignored }).recurrence).toBe('FREQ=DAILY')
  })
})

test('refuses periods over a century', () => {
  for (const text of ['x every 36501 days', 'x in 101 years', 'x every 0 days']) {
    expect(parse(text, context).due_date).toBeUndefined()
  }
})

test('understands everything in the documentation', () => {
  // A Wednesday.
  const context = { today: '2026-01-07', now: '08:00' }
  let section = ''
  let examples = 0
  const wrong: string[] = []
  for (const line of docs.split('\n')) {
    section = /^## (.+)/.exec(line)?.[1] ?? section
    if (!line.startsWith('| `')) continue
    for (const [, text] of line.split(' | ')[0].matchAll(/`([^`]+)`/g)) {
      // Some only mean something behind a name.
      const { content, due_date, due_time, recurrence, wait_until } = parse(`Task ${text}`, context)
      const found = { Dates: due_date, Times: due_time, Repeats: recurrence, Waiting: wait_until }[section]
      const ends = section !== 'Repeats' || /until|ending|ends/.test(text) === !!recurrence?.includes('UNTIL=')
      if (!found || content !== 'Task' || !ends) wrong.push(text)
      examples++
    }
  }
  expect(wrong).toEqual([])
  expect(examples).toBeGreaterThan(100)
})

test('a repeat needs no name in front of it in the date picker', () => {
  expect(parseDate('weekly', context).recurrence).toBe('FREQ=WEEKLY')
  expect(parseDate('Daily at 9', context)).toMatchObject({ recurrence: 'FREQ=DAILY', due_time: '09:00' })
  expect(parseDate('friday', context)).toMatchObject({ due_date: '2026-01-09' })
  expect(parse('weekly', context).recurrence).toBeUndefined()
})

const withTasks: Context = {
  ...context,
  tasks: () => [
    { id: 'paint', name: 'Buy paint', project_id: 'inbox' },
    { id: 'more', name: 'Buy paint on friday', project_id: 'inbox' },
    { id: 'far', name: 'Call Sam', project_id: 'home' },
  ],
}
const refs = (text: string, more: Partial<Context> = {}) => {
  const { content, waits_for, due_date, refs } = parse(text, { ...withTasks, ...more })
  return [content, waits_for, refs.map(({ id }) => id).join(), due_date]
}

test('waits for another task', () => {
  expect(refs('Paint the wall wait until &Buy paint')).toEqual(['Paint the wall', 'paint', '', undefined])
  expect(refs('Paint the wall, hide till &buy paint tomorrow')).toEqual(['Paint the wall', 'paint', '', '2026-01-08'])
  // The longest name, which can have a date in it.
  expect(refs('Paint wait until &buy paint on friday')).toEqual(['Paint', 'more', '', undefined])
  // Only in the same project, which can be typed after it.
  expect(refs('Paint wait until &Call Sam')).toEqual(['Paint wait until Call Sam', undefined, 'far', undefined])
  expect(refs('Paint wait until &Call Sam #Home')).toEqual(['Paint', 'far', '', undefined])
  expect(refs('Paint wait until &Buy paint', { canWait: () => false })).toEqual(['Paint wait until Buy paint', undefined, 'paint', undefined])
  expect(refs('Paint wait until &Buy paint', { waiting: false })).toEqual(['Paint wait until Buy paint', undefined, 'paint', undefined])
})

test('mentions other tasks', () => {
  expect(refs('Ask Bo about &buy paint today')).toEqual(['Ask Bo about buy paint', undefined, 'paint', '2026-01-07'])
  expect(refs('&Call Sam, then &Buy paint and &call sam')).toEqual(['Call Sam, then Buy paint and call sam', undefined, 'far,paint', undefined])
  for (const text of ['Salt & pepper', 'R&D', 'Ask about &nothing', 'B&Buy paint', '&', 'a & Buy paint'])
    expect(refs(text)).toEqual([text, undefined, '', undefined])
  // Only looked for when needed.
  parse('Paint', { ...context, tasks: () => { throw new Error() } })
})
