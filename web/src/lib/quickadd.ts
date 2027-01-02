// Understands task details typed as text, such as
// "Pay rent every month on the 1st at 9:00 #Home @money p1 +anna".

import type { Schedule } from './types'
import { flexibleRule } from './chores'
import { withEnd } from './recurrence'
import { DAY_CODES, addDays, addMonths, daysInMonth, makeDate, weekday, nthWeekday } from './dates'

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
  /** Whether tasks can repeat roughly. Otherwise “every ~2 weeks” is just every two weeks. */
  flexible?: boolean
  today: string
  /** Current time as `HH:MM`, to move times that have passed to tomorrow. */
  now?: string
  projects?: Named[]
  sections?: (Named & { project_id: string })[]
  /** People in a project. */
  people?: (projectId: string) => (Named & { email: string })[]
  /** What can be referred to with `&`. Only asked for when there is one in the text. */
  tasks?: () => (Named & { project_id: string })[]
  /** Those that the text has already, which are meant before others with the same name. */
  refs?: Named[]
  /** What to put in the name for a task that it mentions, instead of what that is called. */
  link?: (task: Named) => string
  /** Whether it can wait for another task in its project, without going in circles. */
  canWait?: (id: string) => boolean
  /** Where the task goes unless the text says otherwise. */
  projectId?: string
  /** Pieces of the text to leave alone. */
  ignored?: Range[]
}

export type Kind = 'wait' | 'repeat' | 'date' | 'time' | 'priority' | 'project' | 'section' | 'label' | 'person' | 'task'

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
  waits_for?: string
  priority?: number
  project_id?: string
  section_id?: string
  assignee_id?: string
  labels: string[]
  /** Other tasks that it only mentions. Their names stay part of the text. */
  refs: { id: string; name: string }[]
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
/** Between the days in a list. */
const AND = '(?:,(?: )?(?:and )?| and | & )'
const NUMBERS = ['one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten']
const NUMBER = NUMBERS.join('|')
/** What a sentence can go on with right after a word. */
const PUNCTUATION = '[,.;:!?]'
/** Where a word ends. */
const END = `(?=${PUNCTUATION}*(?:\\s|$))`
/**
 * What has to follow words that also mean something else, such as “sun” and
 * “daily”: the end, or another detail.
 */
const DETAIL = `(?=[.!?]*\\s*$| (?:at |@|#|/|\\+|p[1-4]${END}|\\d{1,2}(?::\\d|(?: )?[ap]m)|every |each |wait |hide ))`
const NTH = '(\\d{1,2})(?:st|nd|rd|th)'
/** Which one of the month, with the last as -1. */
const PLACES: Record<string, number> = { first: 1, '1st': 1, second: 2, '2nd': 2, third: 3, '3rd': 3, fourth: 4, '4th': 4, last: -1 }
const PLACE = `(${Object.keys(PLACES).join('|')})`
const PERIOD = '(?:morning|afternoon|evening|night)s?'
/** Such as “evening” after a day. */
const PART = `(?: ${PERIOD}${DETAIL})?`
/** Whether a rule by month says on which day. */
const OWN_DAY = /\d(?:st|nd|rd|th)(?!\s+month)|(?:first|last)\s+day/i
/** Such as “apr 15”, “april 15th”, “15 apr” and “15th of april”. */
const MONTH_DAY = `(?:(${MONTH}) (?:the )?(\\d{1,2})(?:st|nd|rd|th)?(?! (?:miles|km|kilometers|meters|people|times|laps|minutes|hours|days|weeks|months|years)${END})|(\\d{1,2})(?:st|nd|rd|th)? (?:of )?(${MONTH}))`

/** Such as “3”, “three” and “other”, or one without. */
function count(text: string | undefined): number {
  const word = text?.toLowerCase() ?? 'a'
  if (NUMBERS.includes(word)) return NUMBERS.indexOf(word) + 1
  if (word === 'a' || word === 'an') return 1
  // A couple of.
  if (word === 'other' || word === 'second' || word.startsWith('a')) return 2
  return word === 'third' ? 3 : parseInt(word)
}

const dayIndex = (text: string) =>
  ['mo', 'tu', 'we', 'th', 'fr', 'sa', 'su'].indexOf(text.slice(0, 2).toLowerCase())
const monthNumber = (text: string) => MONTHS.indexOf(text.slice(0, 3).toLowerCase()) + 1

/** In front of a date that says more. Not that of a repeat. */
const ON_DAY = `(?<!every\\s)(?<!each\\s)(?<!and\\s)(?<!next\\s)(?<!black\\s)(?<!good\\s)(?:this |coming |this coming )?${DAY},? `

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

type Repeat = { rule: string; start: string } | null
/** What can follow “every”, or replaces it. */
type Rule = [pattern: string, (groups: string[], today: string) => Repeat, instead?: boolean]

const LONG = '(?:mon|tues|wednes|thurs|fri|satur|sun)days'
const workdays = (_: string[], today: string): Repeat => ({
  rule: 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR',
  start: weekday(today) > 4 ? nextWeekday(today, 0) : today,
})

const REPEATS: Rule[] = [
  // Before “every month”, which these contain.
  [
    `(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?(?:${NTH}(?: day)?|(first|last) day) of (?:every|each) month`,
    ([nth, word], today) => monthly(1, word ? (word.toLowerCase() === 'last' ? -1 : 1) : Number(nth), today),
    true,
  ],
  [`(?<!every\\s)(?<!each\\s)(?:on )?(?:the )?${PLACE} (${DAY}) of (?:every|each) month`, ([place, day], today) => monthlyOn(1, place, day, today), true],
  // “Every second friday” is every other one.
  [`(?!second (?!${DAY} of ))${PLACE} (${DAY})(?!${AND}${DAY}${END})(?: of (?:the|every|each) month)?`, ([place, day], today) => monthlyOn(1, place, day, today)],
  [`(?:weekday|workday)s?${PART}`, workdays],
  ['on (?:weekday|workday)s', workdays, true],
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
  [`${NTH}(?! (?:${DAY}|weeks?|months?|years?)${END})(?: day)?(?: of (?:the|every|each) month)?`, ([day], today) => monthly(1, Number(day), today)],
  ['last day(?: of (?:the|every) month)?', (_, today) => monthly(1, -1, today)],
  [
    `(?:(other|second|third|${NUMBER}|\\d{1,5}(?:st|nd|rd|th)?) )?(day|week|month|year)s?(?: on (?:the )?(?:${PLACE} (${DAY})|${NTH}|(last day)|(${DAY}(?:${AND}${DAY})*)${PART}))?`,
    ([often, unit, place, placeDay, nth, last, days], today) => {
      const interval = count(often)
      if (interval < 1 || interval > MOST[unit.toLowerCase()]) return null
      if (place) return unit.toLowerCase() === 'month' ? monthlyOn(interval, place, placeDay, today) : null
      if (days) return unit.toLowerCase() === 'week' ? weekly(interval, days, today) : null
      if (nth || last) {
        return unit.toLowerCase() === 'month' ? monthly(interval, last ? -1 : Number(nth), today) : null
      }
      if (unit.toLowerCase() === 'month') return monthly(interval, Number(today.slice(8)), today)
      const freq = { day: 'DAILY', week: 'WEEKLY', year: 'YEARLY' }[unit.toLowerCase()]
      return { rule: withInterval(`FREQ=${freq}`, interval), start: today }
    },
  ],
  // Not “every morning and evening”, nor “every night owl”.
  [`${PERIOD}(?!${AND}(?:noon|${PERIOD})${END})(?! (?:owls?|shifts?|bus|train)${END})`, (_, today) => ({ rule: 'FREQ=DAILY', start: today })],
  [`(?:(other|second) )?(${DAY}(?:${AND}${DAY})*)${PART}`, ([other, days], today) => weekly(other ? 2 : 1, days, today)],
  ['quarter', (_, today) => monthly(3, Number(today.slice(8)), today)],
  [`on (${LONG}(?:${AND}${LONG})*)`, ([days], today) => weekly(1, days, today), true],
  // Not a “weekly report”, nor “the daily”.
  [
    `(?:once (?:a|per) (day|week|month|year)|(?<=\\S\\s)(?<!the\\s)(daily|weekly|monthly|yearly|annually)${DETAIL})`,
    ([unit, word], today) => {
      const often = (unit ?? word).toLowerCase()[0]
      if (often === 'm') return monthly(1, Number(today.slice(8)), today)
      return { rule: `FREQ=${often === 'd' ? 'DAILY' : often === 'w' ? 'WEEKLY' : 'YEARLY'}`, start: today }
    },
    true,
  ],
]

const withInterval = (rule: string, interval: number) => (interval > 1 ? `${rule};INTERVAL=${interval}` : rule)

function monthly(interval: number, day: number, today: string) {
  if (day === 0 || day > 31) return null
  return { rule: `${withInterval('FREQ=MONTHLY', interval)};BYMONTHDAY=${day}`, start: nextMonthDay(today, day) }
}

/** Such as on the first monday. */
function monthlyOn(interval: number, place: string, day: string, today: string) {
  const nth = PLACES[place.toLowerCase()]
  const index = dayIndex(day)
  const on = (month: string) => nthWeekday(month, nth, index)
  const first = on(today)
  return { rule: `${withInterval('FREQ=MONTHLY', interval)};BYDAY=${nth}${DAY_CODES[index]}`, start: first >= today ? first : on(addMonths(`${today.slice(0, 8)}01`, 1)) }
}

function weekly(interval: number, list: string, today: string) {
  const days = [...new Set(list.match(new RegExp(DAY, 'gi'))!.map(dayIndex))].sort()
  const start = days.map((day) => nextWeekday(today, day)).sort()[0]
  return { rule: `${withInterval('FREQ=WEEKLY', interval)};BYDAY=${days.map((day) => DAY_CODES[day])}`, start }
}

type Reading = [pattern: string, (groups: string[], today: string) => string | null]
/** Those that say exactly which day. */
const WRITTEN: Reading[] = [
  [`(\\d{4})-(\\d{1,2})-(\\d{1,2})`, ([year, month, day]) => makeDate(+year, +month, +day)],
  [`(\\d{1,2})([-.])(\\d{1,2})\\2(\\d{4})`, ([day, _, month, year]) => makeDate(+year, +month, +day)],
  [
    `${MONTH_DAY}(?:,? (\\d{4}))?`,
    ([month1, day1, day2, month2, year], today) => {
      const month = monthNumber(month1 ?? month2)
      const day = Number(day1 ?? day2)
      return year ? makeDate(+year, month, day) : nextYearDay(today, month, day)
    },
  ],
]

const DATES: Reading[] = [
  // Before what they contain.
  ['(?:the )?day after tomorrow', (_, today) => addDays(today, 2)],
  [
    `(?:next week (?:on )?(${DAY})|(${DAY}) next week)`,
    ([after, before], today) => addDays(today, 7 - weekday(today) + dayIndex(after ?? before)),
  ],
  ['next weekend', (_, today) => addDays(today, 7 - weekday(today) + 5)],
  ['(?:eod|(?:at )?(?:the )?end of (?:(?:the|this) )?day)', (_, today) => today],
  // The one for work.
  ['(?:at )?(?:the )?end of (?:(?:the|this) )?week', (_, today) => nextWeekday(today, 4)],
  ['(?:eom|(?:at )?(?:the )?end of (?:(?:the|this) )?month)', (_, today) => nextMonthDay(today, -1)],
  ['(?:at )?(?:the )?end of next month', (_, today) => nextMonthDay(addMonths(`${today.slice(0, 8)}01`, 1), -1)],
  ['(?:at )?(?:the )?end of (?:(?:the|this) )?year', (_, today) => `${today.slice(0, 4)}-12-31`],
  ['(?:today|tonight|this (?:morning|afternoon|evening))', (_, today) => today],
  [`(?:tomorrow|tmrw?)${PART}`, (_, today) => addDays(today, 1)],
  ['next year', (_, today) => makeDate(Number(today.slice(0, 4)) + 1, 1, 1)],
  ['next week', (_, today) => addDays(today, 7 - weekday(today))],
  ['next month', (_, today) => addMonths(`${today.slice(0, 8)}01`, 1)],
  ['(?:this |the )?weekend', (_, today) => nextWeekday(today, 5)],
  [`next (${DAY})${PART}`, ([day], today) => addDays(today, 7 - weekday(today) + dayIndex(day))],
  [
    `in (\\d{1,5}|an?|a couple of|${NUMBER}) (day|week|month|year)s?(?:'? time)?`,
    ([text, unit], today) => {
      // Zero counts as one, like “a”.
      const much = count(text) || 1
      if (much > MOST[unit.toLowerCase()]) return null
      if (unit.toLowerCase() === 'day') return addDays(today, much)
      if (unit.toLowerCase() === 'week') return addDays(today, much * 7)
      return addMonths(today, much * (unit.toLowerCase() === 'year' ? 12 : 1))
    },
  ],
  // A weekday in front of it says nothing new. On its own too, as it can belong to a repeat.
  ...WRITTEN.map(([pattern, read]): Reading => [`${ON_DAY}${pattern}`, read]),
  ...WRITTEN,
  // Before single days. Not “sun hats”, “in the sun” and “Black Friday”.
  [
    `(?:(?:this |coming |this coming )(${DAY})|(?<!the\\s)(?<!in\\s)(?<!black\\s)(?<!good\\s)(?:(sun|sat|wed)${DETAIL}|(?!(?:sun|sat|wed)${END})(${DAY})))${PART}`,
    (days, today) => nextWeekday(addDays(today, 1), dayIndex(days.find(Boolean)!)),
  ],
]

const AT = '(?:at |@(?: )?)'
const TIME = [
  `${AT}?(\\d{1,2})(?::(\\d{2}))?\\s?([ap]m|[ap]\\.m\\.)`,
  `${AT}?(\\d{1,2}):(\\d{2})(?:\\s?(?:hrs?|h))?`,
  "(?<!look\\s)(?<!looking\\s)at (\\d{1,2})(?:h|\\s?o'?clock)?",
  `${AT}(\\d{1,2})[.h](\\d{2})`,
  'at (noon)',
].join('|')
/** Such as “in half an hour”. */
const SOON = `in (?:(\\d{1,4}|${NUMBER}) (?:minute|min)s?|(half an|\\d{1,3}|an|${NUMBER}) (?:hour|hr)s?|(\\d{1,3})(?:h|hrs?))`

function parseTime([hour12, minute12, half, hour, minute, bare, hourAt, minuteAt, noon]: string[]): string | null {
  if (noon) return '12:00'
  let h = Number(hour12 ?? hour ?? bare ?? hourAt)
  const m = Number(minute12 ?? minute ?? minuteAt ?? 0)
  if (half) {
    if (h < 1 || h > 12) return null
    h = (h % 12) + (half[0].toLowerCase() === 'p' ? 12 : 0)
  }
  return h < 24 && m < 60 ? `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}` : null
}

/** What is left without some pieces, in order. Doesn't leave a comma on its own. */
function without(text: string, pieces: (Range & { instead?: string })[]): string {
  let rest = ''
  let from = 0
  for (const { start, end, instead } of pieces) {
    rest += text.slice(from, start) + (instead ?? '')
    from = end
    if (instead) continue
    const [mark] = new RegExp(`^${PUNCTUATION}*`).exec(text.slice(end))!
    if (!mark) continue
    rest = rest.trimEnd()
    if (!rest || new RegExp(`${PUNCTUATION}$`).test(rest)) from += mark.length
  }
  const end = text.slice(from)
  return pieces.length && !end.trim() ? rest.trimEnd().replace(/[,;:]+$/, '') : rest + end
}

/** When there is no name in front of it, where “weekly” can only be a repeat. */
export const parseDate = (text: string, context: Context) => parse(/^\s*(?:daily|weekly|monthly|yearly|annually)\b/i.test(text) ? `- ${text}` : text, context)

export function parse(text: string, context: Context): Parsed {
  const matches: Match[] = []
  const parsed: Parsed = { content: text, labels: [], refs: [], matches }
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
    const regex = new RegExp(`(?<!\\S)(?:${pattern.replaceAll(' ', '\\s+')})(?=${PUNCTUATION}*(?:\\s|$))`, 'gi')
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

  const ends = new RegExp(`^${PUNCTUATION}*(?:\\s|$)`)
  // First, as the name of a task can have anything in it.
  const mentions: { match: Match; at: number; task: Named & { project_id?: string } }[] = []
  if (context.tasks && text.includes('&')) {
    const known = context.refs ?? []
    const tasks = context.tasks()
    for (let at = text.indexOf('&'); at >= 0; at = text.indexOf('&', at + 1)) {
      if (at > 0 && !/\s/.test(text[at - 1])) continue
      const rest = text.slice(at + 1)
      const first = rest[0]?.toLowerCase()
      const isNext = ({ name }: Named) => name[0]?.toLowerCase() === first && rest.slice(0, name.length).toLowerCase() === name.toLowerCase() && ends.test(rest.slice(name.length))
      const old = known.find(isNext)
      // The longest one, if possible in this project. There can be many, so without sorting them.
      let other: (typeof tasks)[number] | undefined
      for (const task of tasks) {
        if (!isNext(task)) continue
        const longer = task.name.length - (other?.name.length ?? 0)
        if (longer > 0 || (longer === 0 && task.project_id === context.projectId && other?.project_id !== context.projectId)) other = task
      }
      const task = old && !(other && other.name.length > old.name.length) ? old : other
      if (!task) continue
      const end = at + 1 + task.name.length
      const wait = task !== old && context.waiting !== false && (context.canWait?.(task.id) ?? true) ? /(?<!\S)(?:wait|hide)\s+(?:until|till)\s+$/i.exec(text.slice(0, at)) : null
      if (wait ? claim('wait', wait.index, end) : claim('task', at, end)) mentions.push({ match: matches.at(-1)!, at, task })
    }
  }

  // Before other dates, which it contains.
  const waits = dates('(?:wait|hide) (?:until|till) (?:on )?', (date) => date > today)
  if (context.waiting !== false) parsed.wait_until = last('wait', waits)
  // Then it's just text, rather than a date to do it on.
  else for (const [pattern, read] of waits) passed.push(...find(pattern).filter(({ groups }) => read(groups)))
  const repeat = last(
    'repeat',
    REPEATS.map(([pattern, resolve, instead]) => [
      // The first group is for “every!”.
      instead ? `(\\b\\B)?${pattern}` : `(?:once )?(?:${ROUGHLY} )?(?:every|each)(!)? (?:~(?: )?|${ROUGHLY} )?${pattern}(?: or so)?`,
      ([fromDone, ...groups], text) => {
        const result = resolve(groups, today)
        if (!result) return null
        const rough = new RegExp(`^(?:once\\s+)?${ROUGHLY}|^(?:once\\s+)?\\S+\\s+(?:~|${ROUGHLY})|\\sso$`, 'i').test(text)
        return { rule: (rough && context.flexible !== false && flexibleRule(result.rule)) || result.rule + (fromDone ? ';FROM=DONE' : ''), start: result.start }
      },
    ]),
  )
  parsed.recurrence = repeat?.rule
  let until: string | undefined
  const repeated = matches.find(({ kind }) => kind === 'repeat')
  if (repeated) {
    // Only after what it's about, unlike “open until friday every week”.
    const before = { start: 0, end: repeated.end }
    passed.push(before)
    until = last('repeat', dates('(?<!wait\\s)(?<!hide\\s)(?:until|till|ending|ends) (?:on )?'))
    passed.splice(passed.indexOf(before), 1)
  }
  const onDay: (typeof DATES)[number] = [
    // Not “the 15th floor”.
    `(?<!week\\s)(?<!weeks\\s)(?:due|(?:due )?(?:on|by|from|starting)) (?:the )?${NTH}${DETAIL}`,
    ([day]) => monthly(1, Number(day), today)?.start ?? null,
  ]
  parsed.due_date = last('date', [...dates('(?:(?:due )?(?:(?:on|by|from|starting) )?)'), onDay]) ?? repeat?.start
  const day = matches.find(({ kind }) => kind === 'date')
  const repeats = matches.find(({ kind }) => kind === 'repeat')
  // “Every month from feb 1” is on the 1st, not on the day that it is now.
  if (day && repeats && parsed.recurrence && !OWN_DAY.test(repeats.text)) {
    parsed.recurrence = parsed.recurrence.replace(/BYMONTHDAY=\d+/, `BYMONTHDAY=${Number(parsed.due_date!.slice(8))}`)
  }
  if (parsed.recurrence && until) parsed.recurrence = withEnd(parsed.recurrence, until)
  parsed.due_time = last('time', [[TIME, parseTime]])
  if (day && !parsed.due_time) {
    // Only right after a date, unlike “High Noon”.
    const between = (start: number, end: number) => (start > day.start ? text.slice(day.end, start) : text.slice(end, day.start))
    const noon = find('noon').find(({ start, end }) => !between(start, end).trim() && !dismissed(start, end))
    if (noon && claim('time', noon.start, noon.end)) parsed.due_time = '12:00'
  }
  // “Tonight at 8” is not in the morning.
  const late = /(?:to(night)|(night)s?|evenings?|afternoons?)$/i.exec((day ?? repeats)?.text ?? '')
  if (late && parsed.due_time) {
    const exact = /m/i.test(matches.find(({ kind }) => kind === 'time')!.text)
    const hour = Number(parsed.due_time.slice(0, 2))
    if (!exact && hour > (late[2] ? 4 : 0) && hour < 12) parsed.due_time = `${hour + 12}${parsed.due_time.slice(2)}`
  }
  // “At 5” in the afternoon isn't early in the morning, that has passed.
  const clock = matches.find(({ kind }) => kind === 'time')?.text ?? ''
  if (context.now && parsed.due_time && !parsed.recurrence && parsed.due_date === today && parsed.due_time <= context.now && /^at\s+\d{1,2}(?:\s?o'?clock)?$/i.test(clock)) {
    const later = `${Number(parsed.due_time.slice(0, 2)) + 12}${parsed.due_time.slice(2)}`
    if (later > context.now && later < '24') parsed.due_time = later
  }
  if (context.now && !parsed.due_date && !parsed.due_time) {
    const from = context.now
    const soon = last('date', [[SOON, ([minutes, long, short]) => {
      const hours = long ?? short
      const more = minutes ? count(minutes) : /^half/i.test(hours) ? 30 : count(hours) * 60
      const total = Number(from.slice(0, 2)) * 60 + Number(from.slice(3, 5)) + more
      const time = [Math.floor(total / 60) % 24, total % 60].map((part) => String(part).padStart(2, '0')).join(':')
      return [addDays(today, Math.floor(total / 1440)), time]
    }]])
    if (soon) [parsed.due_date, parsed.due_time] = soon
  }
  if (parsed.due_time && !parsed.due_date) {
    const over = context.now !== undefined && parsed.due_time <= context.now
    parsed.due_date = over ? addDays(today, 1) : today
  }

  parsed.priority = last('priority', [[`(?<!the\\s)p([1-4])(?! (?:of|bus|parking|garage|car park|level|visa|form)${END})`, ([priority]) => Number(priority)]])
  for (const { groups: [label], start, end } of find('@([^\\s@]*[^\\s@,.;:!?])')) {
    if ([...label].length <= 60 && claim('label', start, end) && !parsed.labels.includes(label)) parsed.labels.push(label)
  }

  /** Find the last name after a symbol. Names may contain spaces, the longest wins. */
  const named = <T extends Named>(kind: Kind, symbol: string, options: T[], names: (option: T) => string[]) => {
    const candidates = options
      .flatMap((option) => names(option).map((name) => ({ option, name })))
      .filter(({ name }) => name)
      .sort((a, b) => b.name.length - a.name.length)
    for (let at = text.lastIndexOf(symbol); at >= 0; at = at ? text.lastIndexOf(symbol, at - 1) : -1) {
      if (at > 0 && !/\s/.test(text[at - 1])) continue
      // Not in lower case first, as some letters are two then.
      const rest = text.slice(at + 1)
      const found = candidates.find(({ name }) => rest.slice(0, name.length).toLowerCase() === name.toLowerCase() && ends.test(rest.slice(name.length)))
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

  // Only for the last one. Others are just mentioned.
  const awaited = mentions.findLast(({ match, task }) => match.kind === 'wait')
  parsed.waits_for = awaited?.task.id
  for (const mention of mentions) {
    const { match, at, task } = mention
    if (mention === awaited) continue
    Object.assign(match, { kind: 'task', start: at, text: text.slice(at, match.end) })
    if (!parsed.refs.some(({ id }) => id === task.id)) parsed.refs.push({ id: task.id, name: task.name })
  }

  matches.sort((a, b) => a.start - b.start)
  // Without the symbol, the name of another task is just text.
  parsed.content = without(text, matches.map((match) => {
    const task = match.kind === 'task' && mentions.find((mention) => mention.match === match)?.task
    return !task ? match : context.link ? { ...match, instead: context.link(task) } : { start: match.start, end: match.start + 1 }
  })).replace(/\s+/g, ' ').trim()
  return parsed
}

/** Everything in a text that would be recognized, to leave it alone. */
export function recognized(text: string, context: Context): Ignored[] {
  const ignored: Ignored[] = []
  // Ignoring one can make way for another.
  for (;;) {
    // Links to other tasks stay what they are.
    const matches = parse(text, { ...context, ignored }).matches.filter(({ kind, text }) => kind !== 'task' || !context.refs?.some(({ name }) => `&${name}` === text))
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
  let recurrence = parsed.recurrence ?? current.recurrence
  const due_time = parsed.due_time ?? current.due_time
  let due_date = typed.has('date') || typed.has('repeat') || typed.has('time') ? (parsed.due_date ?? null) : current.due_date
  // “Every month” is on the day of the date, as opposed to “every 15th”.
  const repeat = parsed.matches.find(({ kind }) => kind === 'repeat')?.text ?? ''
  const monthly = /FREQ=MONTHLY.*BYMONTHDAY=\d/.test(parsed.recurrence ?? '') && !OWN_DAY.test(repeat)
  // “Every 5 jan” has a date too, as opposed to “every 2 years”.
  const yearly = parsed.recurrence === 'FREQ=YEARLY' && /\d/.test(repeat) && !/year|annual/i.test(repeat)
  // A time says nothing about the date, and neither does something like "every
  // day", as opposed to "every Friday".
  const vague = !typed.has('date') && (!typed.has('repeat') || monthly || (!yearly && !/BY/.test(parsed.recurrence!)))
  if (vague && current.due_date && (!typed.has('repeat') || current.due_date >= today)) {
    due_date = current.due_date
    if (monthly) recurrence = recurrence!.replace(/BYMONTHDAY=\d+/, `BYMONTHDAY=${Number(due_date.slice(8))}`)
  }
  return { due_date, due_time, recurrence }
}
