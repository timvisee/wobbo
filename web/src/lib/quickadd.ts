// Understands task details typed as text, such as
// "Pay rent every month on the 1st at 9:00 #Home @money p1 +anna".

import type { Schedule } from './types'
import { flexibleRule } from './chores'
import { DAY_CODES, addDays, addMonths, daysInMonth, makeDate, weekday } from './dates'

interface Named {
  id: string
  name: string
}

/** A piece of the text. */
export interface Range {
  start: number
  end: number
}

export interface Ignored extends Range {
  /** Was there before typing, so a click doesn't give it a meaning. */
  fixed?: boolean
}

export interface Context {
  /** Whether tasks can be told to wait, on by default. */
  waiting?: boolean
  today: string
  /** Current time as `HH:MM`, to move times that have passed to tomorrow. */
  now?: string
  projects?: Named[]
  sections?: (Named & { project_id: string })[]
  /** People in a project. */
  people?: (projectId: string) => (Named & { email: string })[]
  /** Where the task goes unless the text says otherwise. */
  projectId?: string
  /** Pieces of the text to leave alone. */
  ignored?: Range[]
}

export type Kind = 'wait' | 'repeat' | 'date' | 'time' | 'priority' | 'project' | 'section' | 'label' | 'person'

export interface Match extends Range {
  kind: Kind
  text: string
}

export interface Parsed {
  content: string
  due_date?: string
  due_time?: string
  recurrence?: string
  wait_until?: string
  priority?: number
  project_id?: string
  section_id?: string
  assignee_id?: string
  labels: string[]
  matches: Match[]
}

const DAY = '(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?'
const MONTH =
  '(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)'
const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec']
/** A century, which the server accepts as well. */
const MOST: Record<string, number> = { day: 36_500, week: 5_200, month: 1_200, year: 100 }
/** Makes a schedule flexible, like “~” and “or so” do. */
const ROUGHLY = '(?:about|roughly|around)'
const NTH = '(\\d{1,2})(?:st|nd|rd|th)'
/** Such as “apr 15”, “april 15th”, “15 apr” and “15th of april”. */
const MONTH_DAY = `(?:(${MONTH}) (?:the )?(\\d{1,2})(?:st|nd|rd|th)?|(\\d{1,2})(?:st|nd|rd|th)? (?:of )?(${MONTH}))`

const dayIndex = (text: string) =>
  ['mo', 'tu', 'we', 'th', 'fr', 'sa', 'su'].indexOf(text.slice(0, 2).toLowerCase())
const monthNumber = (text: string) => MONTHS.indexOf(text.slice(0, 3).toLowerCase()) + 1

/** The first day matching a weekday, on or after a date. */
const nextWeekday = (from: string, day: number) => addDays(from, (day - weekday(from) + 7) % 7)

function nextMonthDay(from: string, day: number): string {
  for (let month = `${from.slice(0, 8)}01`; ; month = addMonths(month, 1)) {
    const last = daysInMonth(month)
    const date = `${month.slice(0, 8)}${String(day === -1 ? last : Math.min(day, last)).padStart(2, '0')}`
    if (date >= from) return date
  }
}

function nextYearDay(from: string, month: number, day: number): string | null {
  const year = Number(from.slice(0, 4))
  // Up to eight years ahead, for February 29.
  for (let n = 0; n <= 8; n++) {
    const date = makeDate(year + n, month, day)
    if (date && date >= from) return date
  }
  return null
}

type Rule = [pattern: string, (groups: string[], today: string) => { rule: string; start: string } | null]

const REPEATS: Rule[] = [
  [
    '(?:weekday|workday)s?',
    (_, today) => ({
      rule: 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR',
      start: weekday(today) > 4 ? nextWeekday(today, 0) : today,
    }),
  ],
  ['weekend', (_, today) => ({ rule: 'FREQ=WEEKLY;BYDAY=SA', start: nextWeekday(today, 5) })],
  // Before days of the month, as “every 15th apr” starts with one of those.
  [
    `(?:year on (?:the )?)?${MONTH_DAY}`,
    ([month1, day1, day2, month2], today) => {
      const start = nextYearDay(today, monthNumber(month1 ?? month2), Number(day1 ?? day2))
      return start ? { rule: 'FREQ=YEARLY', start } : null
    },
  ],
  // Before single days, as this also starts with a number.
  [`${NTH}(?: day)?(?: of (?:the|every|each) month)?`, ([day], today) => monthly(1, Number(day), today)],
  ['last day(?: of (?:the|every) month)?', (_, today) => monthly(1, -1, today)],
  [
    `(?:(other|\\d{1,5}) )?(day|week|month|year)s?(?: on (?:the )?(?:${NTH}|(last day)|(${DAY}(?:(?:, ?| and |, and )${DAY})*)))?`,
    ([count, unit, nth, last, days], today) => {
      const interval = count?.toLowerCase() === 'other' ? 2 : Number(count ?? 1)
      if (interval < 1 || interval > MOST[unit.toLowerCase()]) return null
      if (days) return unit.toLowerCase() === 'week' ? weekly(interval, days, today) : null
      if (nth || last) {
        return unit.toLowerCase() === 'month' ? monthly(interval, last ? -1 : Number(nth), today) : null
      }
      if (unit.toLowerCase() === 'month') return monthly(interval, Number(today.slice(8)), today)
      const freq = { day: 'DAILY', week: 'WEEKLY', year: 'YEARLY' }[unit.toLowerCase()]
      return { rule: withInterval(`FREQ=${freq}`, interval), start: today }
    },
  ],
  [`(?:(other) )?(${DAY}(?:(?:, ?| and |, and )${DAY})*)`, ([other, days], today) => weekly(other ? 2 : 1, days, today)],
]

const withInterval = (rule: string, interval: number) => (interval > 1 ? `${rule};INTERVAL=${interval}` : rule)

function monthly(interval: number, day: number, today: string) {
  if (day === 0 || day > 31) return null
  return { rule: `${withInterval('FREQ=MONTHLY', interval)};BYMONTHDAY=${day}`, start: nextMonthDay(today, day) }
}

function weekly(interval: number, list: string, today: string) {
  const days = [...new Set(list.match(new RegExp(DAY, 'gi'))!.map(dayIndex))].sort()
  const start = days.map((day) => nextWeekday(today, day)).sort()[0]
  return { rule: `${withInterval('FREQ=WEEKLY', interval)};BYDAY=${days.map((day) => DAY_CODES[day])}`, start }
}

const DATES: [string, (groups: string[], today: string) => string | null][] = [
  ['(?:today|tod)', (_, today) => today],
  ['(?:tomorrow|tmrw?|tom)', (_, today) => addDays(today, 1)],
  ['next week', (_, today) => addDays(today, 7 - weekday(today))],
  ['next month', (_, today) => addMonths(`${today.slice(0, 8)}01`, 1)],
  ['(?:this |the )?weekend', (_, today) => nextWeekday(today, 5)],
  [`next (${DAY})`, ([day], today) => addDays(today, 7 - weekday(today) + dayIndex(day))],
  [
    'in (\\d{1,5}|an?) (day|week|month|year)s?',
    ([text, unit], today) => {
      const count = Number(text) || 1
      if (count > MOST[unit.toLowerCase()]) return null
      if (unit.toLowerCase() === 'day') return addDays(today, count)
      if (unit.toLowerCase() === 'week') return addDays(today, count * 7)
      return addMonths(today, count * (unit.toLowerCase() === 'year' ? 12 : 1))
    },
  ],
  ['(\\d{4})-(\\d{1,2})-(\\d{1,2})', ([year, month, day]) => makeDate(+year, +month, +day)],
  [
    `${MONTH_DAY}(?:,? (\\d{4}))?`,
    ([month1, day1, day2, month2, year], today) => {
      const month = monthNumber(month1 ?? month2)
      const day = Number(day1 ?? day2)
      return year ? makeDate(+year, month, day) : nextYearDay(today, month, day)
    },
  ],
  [`(?:this )?(${DAY})`, ([day], today) => nextWeekday(addDays(today, 1), dayIndex(day))],
]

function parseTime([hour12, minute12, half, hour, minute, bare]: string[]): string | null {
  let h = Number(hour12 ?? hour ?? bare)
  const m = Number(minute12 ?? minute ?? 0)
  if (half) {
    if (h < 1 || h > 12) return null
    h = (h % 12) + (half.toLowerCase() === 'pm' ? 12 : 0)
  }
  return h < 24 && m < 60 ? `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}` : null
}

export function parse(text: string, context: Context): Parsed {
  const matches: Match[] = []
  const parsed: Parsed = { content: text, labels: [], matches }
  const { today, ignored = [] } = context
  const overlaps = (start: number, end: number) => (other: Range) => start < other.end && end > other.start
  /** Also not a part of it, so “friday” doesn't take over from “every friday”. */
  const dismissed = (start: number, end: number) => ignored.some((range) => start >= range.start && end <= range.end)

  /** Claim a piece of text, unless it is taken or the user said to ignore it. */
  const claim = (kind: Kind, start: number, end: number): boolean => {
    if (dismissed(start, end) || matches.some(overlaps(start, end))) return false
    matches.push({ kind, start, end, text: text.slice(start, end) })
    return true
  }

  /** Find whole words matching a pattern. */
  const find = (pattern: string) => {
    const regex = new RegExp(`(?<!\\S)(?:${pattern.replaceAll(' ', '\\s+')})(?!\\S)`, 'gi')
    return [...text.matchAll(regex)].map((match) => ({ groups: match.slice(1), start: match.index, end: match.index + match[0].length }))
  }

  /** What had a meaning but was followed by another of its kind. Parts of it have none. */
  const passed: Range[] = []
  /**
   * Claim the last text that means something, as people correct themselves by
   * typing on. Where patterns overlap, the first one is right.
   */
  const last = <T>(kind: Kind, patterns: [string, (groups: string[], text: string) => T | null][]): T | undefined => {
    const found: (Range & { value: T })[] = []
    for (const [pattern, read] of patterns) {
      for (const { groups, start, end } of find(pattern)) {
        if (dismissed(start, end) || [matches, passed, found].some((taken) => taken.some(overlaps(start, end)))) continue
        const value = read(groups, text.slice(start, end))
        if (value !== null) found.push({ start, end, value })
      }
    }
    if (!found.length) return
    const best = found.reduce((a, b) => (b.start > a.start ? b : a))
    claim(kind, best.start, best.end)
    passed.push(...found)
    return best.value
  }
  const dates = (before: string, accept: (date: string) => boolean = () => true) =>
    DATES.map(([pattern, resolve]): [string, (groups: string[]) => string | null] => [
      `${before}${pattern}`,
      (groups) => {
        const date = resolve(groups, today)
        return date && accept(date) ? date : null
      },
    ])

  // Before other dates, which it contains.
  if (context.waiting !== false) parsed.wait_until = last('wait', dates('(?:wait|hide) (?:until|till) (?:on )?', (date) => date > today))
  const repeat = last(
    'repeat',
    REPEATS.map(([pattern, resolve]) => [
      `(?:${ROUGHLY} )?every(!)? (?:~(?: )?|${ROUGHLY} )?${pattern}(?: or so)?`,
      ([fromDone, ...groups], text) => {
        const result = resolve(groups, today)
        if (!result) return null
        const rough = new RegExp(`^${ROUGHLY}|^\\S+\\s+(?:~|${ROUGHLY})|\\sso$`, 'i').test(text)
        return { rule: (rough && flexibleRule(result.rule)) || result.rule + (fromDone ? ';FROM=DONE' : ''), start: result.start }
      },
    ]),
  )
  parsed.recurrence = repeat?.rule
  parsed.due_date = last('date', dates('(?:(?:on|by|from|starting) )?')) ?? repeat?.start
  parsed.due_time = last('time', [
    ['(?:at )?(\\d{1,2})(?::(\\d{2}))?\\s?(am|pm)|(?:at )?(\\d{1,2}):(\\d{2})|at (\\d{1,2})', parseTime],
  ])
  if (parsed.due_time && !parsed.due_date) {
    const over = context.now !== undefined && parsed.due_time <= context.now
    parsed.due_date = over ? addDays(today, 1) : today
  }

  parsed.priority = last('priority', [['p([1-4])', ([priority]) => Number(priority)]])
  for (const { groups: [label], start, end } of find('@([^\\s@]+)')) {
    if ([...label].length <= 60 && claim('label', start, end) && !parsed.labels.includes(label)) parsed.labels.push(label)
  }

  /** Find the last name after a symbol. Names may contain spaces, the longest wins. */
  const named = <T extends Named>(kind: Kind, symbol: string, options: T[], names: (option: T) => string[]) => {
    const candidates = options
      .flatMap((option) => names(option).map((name) => ({ option, name: name.toLowerCase() })))
      .filter(({ name }) => name)
      .sort((a, b) => b.name.length - a.name.length)
    for (let at = text.lastIndexOf(symbol); at >= 0; at = at ? text.lastIndexOf(symbol, at - 1) : -1) {
      if (at > 0 && !/\s/.test(text[at - 1])) continue
      const rest = text.slice(at + 1).toLowerCase()
      const found = candidates.find(({ name }) => rest.startsWith(name) && !/\S/.test(rest[name.length] ?? ''))
      if (found && claim(kind, at, at + 1 + found.name.length)) return found.option
    }
  }
  parsed.project_id = named('project', '#', context.projects ?? [], (project) => [project.name])?.id
  const projectId = parsed.project_id ?? context.projectId
  if (projectId) {
    const sections = (context.sections ?? []).filter((section) => section.project_id === projectId)
    parsed.section_id = named('section', '/', sections, (section) => [section.name])?.id
    parsed.assignee_id = named('person', '+', context.people?.(projectId) ?? [], (person) => [
      person.name,
      person.name.split(' ')[0],
      person.email,
    ])?.id
  }

  matches.sort((a, b) => b.start - a.start)
  for (const { start, end } of matches) parsed.content = parsed.content.slice(0, start) + parsed.content.slice(end)
  matches.reverse()
  parsed.content = parsed.content.replace(/\s+/g, ' ').trim()
  return parsed
}

/** Everything in a text that would be recognized, to leave it alone. */
export function recognized(text: string, context: Context): Ignored[] {
  const ignored: Ignored[] = []
  // Ignoring one can make way for another.
  for (;;) {
    const { matches } = parse(text, { ...context, ignored })
    if (!matches.length) return ignored
    ignored.push(...matches.map(({ start, end }) => ({ start, end, fixed: true })))
  }
}

/** Keep ignoring the same words after an edit, which left the cursor somewhere. */
export function moveIgnored(ignored: Ignored[], before: string, after: string, caret: number): Ignored[] {
  // What was replaced. The cursor tells which one of two equal words it was.
  const most = Math.min(before.length, after.length - caret)
  let same = 0
  while (same < most && before.at(-1 - same) === after.at(-1 - same)) same++
  const to = before.length - same
  let from = 0
  while (from < Math.min(to, after.length - same) && before[from] === after[from]) from++
  const typed = after.slice(from, after.length - same)
  const shift = after.length - before.length

  return ignored.flatMap((range) => {
    const { start, end } = range
    // Typing on at the end of a word.
    if (end === from && to === from) return [{ ...range, end: end + /^\S*/.exec(typed)![0].length }]
    if (end <= from) return [range]
    if (start >= to) return [{ ...range, start: start + shift, end: end + shift }]
    // Changing a part of it, such as fixing a typo.
    if (start <= from && to <= end && to - from < end - start) return [{ ...range, end: end + shift }]
    return []
  })
}

/** The schedule of an existing task after typing something. */
export function reschedule(current: Schedule, parsed: Parsed, today: string): Schedule {
  const typed = new Set(parsed.matches.map(({ kind }) => kind))
  const recurrence = parsed.recurrence ?? current.recurrence
  const due_time = parsed.due_time ?? current.due_time
  let due_date = typed.has('date') || typed.has('repeat') || typed.has('time') ? (parsed.due_date ?? null) : current.due_date
  // A time says nothing about the date, and neither does something like "every
  // day", as opposed to "every Friday".
  const vague = !typed.has('date') && (!typed.has('repeat') || !/BY/.test(parsed.recurrence!))
  if (vague && current.due_date && (!typed.has('repeat') || current.due_date >= today)) due_date = current.due_date
  return { due_date, due_time, recurrence }
}
