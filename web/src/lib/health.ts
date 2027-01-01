// Tells administrators whether their server is fine, and what to do when it isn't.
import { formatBytes, type Backup, type Job, type Options } from './admin'

export type Count = 'users' | 'active_week' | 'active_today' | 'admins' | 'projects' | 'shared' | 'tasks' | 'open' | 'added_today' | 'completed_today' | 'completed_week' | 'completed' | 'comments' | 'trash' | 'guest_links' | 'api_keys' | 'webhooks' | 'broken_webhooks' | 'waiting_deliveries'
export interface ServerInfo {
  version: string
  started_at: number
  database: string
  database_bytes: number
  /** What is free and in total, unless the database is elsewhere. */
  disk: [free: number, total: number] | null
  public_url: string
  password_login: boolean
  sso: string | null
  webhooks: boolean
  /** Whether there is something to encrypt the keys of other apps with: from the settings, a file, or not at all. */
  secret_key: 'set' | 'file' | 'missing'
  mail: { host: string; from: string; problem: { at: number; message: string } | null } | null
}

export interface Check {
  name: string
  /** A note is worth knowing, but may well be what someone wants. */
  level: 'good' | 'note' | 'bad'
  text: string
  /** What to do about it. */
  advice?: string
  link?: { path: string; title: string }
}

interface Found {
  server: ServerInfo
  counts: Record<Count, number>
  jobs: Job[]
  backups: Backup[]
  options: Options
  /** What the server noticed itself, of which only the errors aren't checked here. */
  problems?: { name: string; title: string; detail: string }[]
  /** How this page was opened. */
  address: string
  now: number
  /** Describes a moment, such as “2 hours ago”. */
  ago: (at: number) => string
}

const HOUR_MS = 3_600_000
const DAY_MS = 24 * HOUR_MS
/** From here on, a real database server is worth the effort. */
const MANY = 1000
/** With less than this, a disk can be full before anyone looks. */
const LITTLE_ROOM = 500_000_000

const MAINTENANCE = '/admin/maintenance'

const isNear = (host: string) => host === 'localhost' || host.endsWith('.localhost') || host === '[::1]' || host.startsWith('127.')
function parse(address: string): URL | undefined {
  try {
    return new URL(address)
  } catch {
    // Someone typed it, so it can be anything.
  }
}

function checkBackups({ server, jobs, backups, options, now, ago }: Found): Check {
  const check = { name: 'Backups', link: { path: MAINTENANCE, title: 'Backups' } }
  const job = jobs.find(({ name }) => name === 'backup')
  if (!job?.available) return { name: 'Backups', level: 'bad', text: 'There is no place for them', advice: 'Set WOBBO_BACKUP_DIR to a folder that the server can write to.' }
  const last = backups[0]
  const kept = last && `Last one ${ago(last.at)}, ${backups.length} kept`
  if (job.last?.failed) return { ...check, level: 'bad', text: `The last one failed: ${job.last.message}`, advice: last ? `The latest that worked is from ${ago(last.at)}.` : 'There is no backup yet.' }
  if (!options.backup_days) return { ...check, level: 'bad', text: 'Automatic backups are turned off.', advice: last ? `The last one was made ${ago(last.at)}.` : 'Without one, everything is gone when the disk breaks.' }
  if (!last) return { ...check, level: now - server.started_at < HOUR_MS || job.running ? 'note' : 'bad', text: job.running ? 'The first one is being made' : 'There are none yet', advice: job.running ? undefined : 'Make one now, to see that it works.' }
  // A day extra, for a server that isn't always on.
  if (now - last.at > (options.backup_days + 1) * DAY_MS) return { ...check, level: 'bad', text: kept, advice: 'That is longer ago than it should be. Make one now, to see what is wrong.' }
  return { ...check, level: 'good', text: kept }
}

function checkConnection({ server, address }: Found): Check[] {
  const here = new URL(address)
  const configured = parse(server.public_url)
  const checks: Check[] = []
  if (here.protocol === 'https:') checks.push({ name: 'Connection', level: 'good', text: 'Encrypted with HTTPS' })
  else if (isNear(here.hostname)) checks.push({ name: 'Connection', level: configured?.protocol === 'https:' || isNear(configured?.hostname ?? '') ? 'good' : 'note', text: 'Only on this computer', advice: configured?.protocol === 'https:' || isNear(configured?.hostname ?? '') ? undefined : 'Others connect without encryption, so people on the network could read along. HTTPS solves that.' })
  else checks.push({ name: 'Connection', level: 'bad', text: 'Not encrypted', advice: 'Others on the network could read passwords and tasks, and browsers don’t allow notifications. Put a reverse proxy with HTTPS in front.' })
  if (configured?.origin === here.origin) checks.push({ name: 'Address', level: 'good', text: server.public_url })
  // Someone who works on the server itself opens it in another way on purpose.
  else checks.push({ name: 'Address', level: isNear(here.hostname) ? 'note' : 'bad', text: `Set to ${server.public_url}, but you opened ${here.origin}`, advice: `Links in emails${server.sso ? ' and single sign-on use' : ' use'} the first one. If people can’t open that, set WOBBO_PUBLIC_URL to ${here.origin} and restart.` })
  return checks
}

function checkRoom({ server }: Found): Check {
  const size = `The database is ${formatBytes(server.database_bytes)}`
  if (!server.disk) return { name: 'Storage', level: 'good', text: `${size} (${server.database})` }
  const [free, total] = server.disk
  const text = `${formatBytes(free)} free of ${formatBytes(total)}. ${size}`
  // The next backup needs as much as the database.
  if (free < Math.max(LITTLE_ROOM, server.database_bytes * 2)) return { name: 'Storage', level: 'bad', text, advice: 'When it’s full, nothing can be saved anymore. Make room on the disk, or keep fewer backups.', link: { path: MAINTENANCE, title: 'Backups' } }
  return { name: 'Storage', level: 'good', text }
}

function checkEmail({ server: { mail }, ago }: Found): Check {
  if (!mail) return { name: 'Email', level: 'note', text: 'Not set up', advice: 'It’s optional. People can then get a link when they forget their password, and invites and reminders by email.' }
  const link = { path: MAINTENANCE, title: 'Send a test' }
  if (mail.problem) return { name: 'Email', level: 'bad', text: `The last one wasn’t sent, ${ago(mail.problem.at)}`, advice: mail.problem.message, link }
  return { name: 'Email', level: 'good', text: `Sent from ${mail.from} through ${mail.host}`, link }
}

const JOBS: Record<Job['name'], string> = { 'clean-up': 'Clean up', backup: 'Backups', optimize: 'Optimize', webhooks: 'Waiting webhooks', sync: 'Sync accounts' }

/** Everything there is to say, what needs attention first. */
export function checkHealth(found: Found): Check[] {
  const { server, counts, jobs, options } = found
  const checks = [checkBackups(found), ...checkConnection(found), checkRoom(found), checkEmail(found)]
  if (options.maintenance) checks.push({ name: 'Maintenance', level: 'bad', text: 'The server is closed for everyone else', link: { path: MAINTENANCE, title: 'Open it again' } })
  for (const { name, last } of jobs) if (last?.failed && name !== 'backup') checks.push({ name: JOBS[name], level: 'bad', text: `Failed: ${last.message}`, link: { path: MAINTENANCE, title: 'Have a look' } })
  for (const { name, title, detail } of found.problems ?? []) if (name === 'errors') checks.push({ name: 'Errors', level: 'bad', text: title, advice: detail })
  if (counts.broken_webhooks) checks.push({ name: 'Webhooks', level: 'note', text: `${counts.broken_webhooks.toLocaleString()} stopped because of problems`, advice: 'Whoever made them can see why, under Settings, API.' })
  if (server.database === 'SQLite' && counts.users > MANY) checks.push({ name: 'Database', level: 'note', text: `SQLite with ${counts.users.toLocaleString()} people can get slow`, advice: 'It does one thing at a time. PostgreSQL is a better fit for this many.' })
  if (server.secret_key === 'missing') checks.push({ name: 'Secret key', level: 'note', text: 'Not set', advice: 'People can’t keep their tasks in sync with another app without it. Set WOBBO_SECRET_KEY to a long random text, such as from “openssl rand -base64 32”, and restart.' })
  if (counts.admins === 1 && counts.users > 1) checks.push({ name: 'Administrators', level: 'note', text: 'Only you', advice: 'With a second one, someone can still get in when you can’t.', link: { path: '/admin/people', title: 'People' } })
  if (options.open_signup) checks.push({ name: 'Sign-up', level: 'note', text: 'Open to anyone who can reach this server', link: { path: '/admin/settings', title: 'Change this' } })
  const order = { bad: 0, note: 1, good: 2 }
  return checks.sort((a, b) => order[a.level] - order[b.level])
}
