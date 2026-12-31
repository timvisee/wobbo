// Dates are handled as `YYYY-MM-DD` text. Calculations happen in UTC so that
// daylight saving time can't get in the way.

import type { Schedule } from './types'

const english = typeof navigator !== 'undefined' && navigator.language.startsWith('en')
const locale = english ? navigator.language : 'en-GB'

/** Preferences of the user. */
export const formatting: { hour12?: boolean } = {}

export const DAY_CODES = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU']
export const DAY_NAMES = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday']

const pad = (n: number) => String(n).padStart(2, '0')
const utc = (date: string) => new Date(`${date}T00:00:00Z`)
const iso = (date: Date) => date.toISOString().slice(0, 10)

/** Local calendar day of a moment. */
export function localDate(at: Date | number = new Date()): string {
  const date = new Date(at)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

/** Build a date, or null if there is no such day. Months count from 1. */
export function makeDate(year: number, month: number, day: number): string | null {
  const text = `${year}-${pad(month)}-${pad(day)}`
  const date = utc(text)
  return !Number.isNaN(date.getTime()) && iso(date) === text ? text : null
}

export function addDays(date: string, days: number): string {
  const result = utc(date)
  result.setUTCDate(result.getUTCDate() + days)
  return iso(result)
}

/** Add months, clamping to the end of shorter months. */
export function addMonths(date: string, months: number): string {
  const [year, month, day] = date.split('-').map(Number)
  const first = new Date(Date.UTC(year, month - 1 + months, 1))
  return `${iso(first).slice(0, 8)}${pad(Math.min(day, daysInMonth(iso(first))))}`
}

export function daysInMonth(date: string): number {
  const [year, month] = date.split('-').map(Number)
  return new Date(Date.UTC(year, month, 0)).getUTCDate()
}

/** Days from `a` to `b`. */
export function daysBetween(a: string, b: string): number {
  return Math.round((utc(b).getTime() - utc(a).getTime()) / 86_400_000)
}

/** 0 for Monday up to 6 for Sunday. */
export function weekday(date: string): number {
  return (utc(date).getUTCDay() + 6) % 7
}

export function format(date: string, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' }).format(utc(date))
}

/** Short and relative where that is clearer: Today, Friday, 5 Jan. */
export function formatDate(date: string, today: string): string {
  const days = daysBetween(today, date)
  if (days === 0) return 'Today'
  if (days === 1) return 'Tomorrow'
  if (days === -1) return 'Yesterday'
  if (days > 1 && days < 7) return DAY_NAMES[weekday(date)]
  const year = date.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric'
  return format(date, { day: 'numeric', month: 'short', year })
}

/** Above what happened on a day, with the weekday as that is easier to remember. */
export function formatPastDay(date: string, today: string): string {
  if (Math.abs(daysBetween(date, today)) < 2) return formatDate(date, today)
  const year = date.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric'
  return format(date, { weekday: 'long', day: 'numeric', month: 'short', year })
}

/** Within a sentence: today, Friday, 5 Jan. */
export const inText = (date: string, today: string) => formatDate(date, today).replace(/^(Today|Tomorrow|Yesterday)$/, (word) => word.toLowerCase())

export function formatTime(time: string, hour12: boolean | null | undefined = formatting.hour12): string {
  const [hour, minute] = time.split(':').map(Number)
  return new Intl.DateTimeFormat(typeof navigator === 'undefined' ? locale : navigator.language, {
    hour: 'numeric',
    minute: '2-digit',
    // Not `hour12: false`, which writes midnight as 24:00 in some languages.
    hourCycle: hour12 == null ? undefined : hour12 ? 'h12' : 'h23',
  }).format(new Date(2000, 0, 1, hour, minute))
}

export function formatSchedule(schedule: Schedule, today: string): string {
  if (!schedule.due_date) return ''
  const date = formatDate(schedule.due_date, today)
  return schedule.due_time ? `${date} ${formatTime(schedule.due_time)}` : date
}

export function formatMoment(at: number): string {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: 'medium',
    timeStyle: 'short',
    hourCycle: formatting.hour12 === undefined ? undefined : formatting.hour12 ? 'h12' : 'h23',
  }).format(at)
}

export function ordinal(n: number): string {
  const suffix = n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th')
  return `${n}${suffix}`
}

/** Describe a recurrence rule, in words that quick add understands too. */
/** Which weekday of a month, as used in rules. */
export const NTH_NAMES: Record<number, string> = { 1: 'first', 2: 'second', 3: 'third', 4: 'fourth', [-1]: 'last' }

/** Such as the second monday in the month of a date, or the last with -1. */
export function nthWeekday(date: string, nth: number, day: number): string {
  const first = `${date.slice(0, 8)}01`
  const start = addDays(first, (day - weekday(first) + 7) % 7)
  if (nth > 0) return addDays(start, (nth - 1) * 7)
  return addDays(start, Math.floor((daysInMonth(first) - Number(start.slice(8))) / 7) * 7)
}

export function describeRule(rule: string): string {
  const [, year, month, day] = /;UNTIL=(\d{4})(\d\d)(\d\d)/.exec(rule) ?? []
  if (!year) return describeRepeat(rule)
  return `${describeRepeat(rule.replace(/;UNTIL=\d+/, ''))} until ${format(`${year}-${month}-${day}`, { day: 'numeric', month: 'short', year: 'numeric' })}`
}

function describeRepeat(rule: string): string {
  const parts = Object.fromEntries(rule.split(';').map((part) => part.split('=')))
  const interval = Number(parts.INTERVAL ?? 1)
  const every = parts.FLEX ? 'about every' : parts.FROM === 'DONE' ? 'every!' : 'every'
  const unit = { DAILY: 'day', WEEKLY: 'week', MONTHLY: 'month', YEARLY: 'year' }[parts.FREQ as string]
  const period = interval === 1 ? `${every} ${unit}` : `${every} ${interval} ${unit}s`
  if (parts.BYDAY === 'MO,TU,WE,TH,FR' && interval === 1) return `${every} weekday`
  const [, nth, code] = /^(-?\d)(\w\w)$/.exec(parts.BYDAY ?? '') ?? []
  if (nth) {
    const day = `${NTH_NAMES[Number(nth)]} ${DAY_NAMES[DAY_CODES.indexOf(code)]}`
    return interval === 1 ? `${every} ${day} of the month` : `${period} on the ${day}`
  }
  if (parts.BYDAY) {
    const codes = (parts.BYDAY as string).split(',')
    const days = codes.map((code) => DAY_NAMES[DAY_CODES.indexOf(code)].slice(0, 3)).join(', ')
    return interval === 1 ? `${every} ${days}` : `${period} on ${days}`
  }
  if (parts.BYMONTHDAY && parts.FREQ === 'MONTHLY') {
    const day = parts.BYMONTHDAY === '-1' ? 'last day' : ordinal(Number(parts.BYMONTHDAY))
    return `${period} on the ${day}`
  }
  return period
}
