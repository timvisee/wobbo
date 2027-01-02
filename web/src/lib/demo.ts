// For demo accounts, which are deleted after a while.

const MINUTE = 60_000
const HOUR = 60 * MINUTE

/** Such as “23 hours”, or “23h” where there is little space. Rounded down, so that it never promises too much. */
export function timeLeft(until: number, now: number, short = false): string {
  const left = until - now
  const [count, unit] = left >= 72 * HOUR ? [left / (24 * HOUR), 'day'] : left >= HOUR ? [left / HOUR, 'hour'] : [left / MINUTE, 'minute']
  const whole = Math.floor(count as number)
  if (whole < 1) return short ? '<1m' : 'less than a minute'
  return short ? `${whole}${(unit as string)[0]}` : `${whole} ${unit}${whole === 1 ? '' : 's'}`
}

/** What opens the demo on another device. The part after # isn't sent to the server, so that it's in no log. */
export const demoLink = (origin: string, email: string, code: string) => `${origin}/#demo=${encodeURIComponent(email)}&code=${encodeURIComponent(code)}`

export function readDemoLink(hash: string): { email: string; code: string } | undefined {
  const given = new URLSearchParams(hash.slice(1))
  const [email, code] = [given.get('demo'), given.get('code')]
  return email && code ? { email, code } : undefined
}
