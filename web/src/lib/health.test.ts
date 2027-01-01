import { expect, test } from 'vitest'
import type { Options } from './admin'
import { checkHealth } from './health'

type Found = Parameters<typeof checkHealth>[0]
const NOW = 1_800_000_000_000
const DAY = 86_400_000

function found(change: Partial<Omit<Found, 'server'>> & { server?: Partial<Found['server']> } = {}): Found {
  return {
    counts: { users: 2, admins: 2, broken_webhooks: 0 } as Found['counts'],
    jobs: [{ name: 'backup', available: true, running: false, every_days: 1, last: { started_at: NOW - DAY / 2, finished_at: NOW, failed: false, message: '' } }],
    backups: [{ name: 'a', bytes: 1, at: NOW - DAY / 2 }],
    options: { backup_days: 1, maintenance: false, open_signup: false } as Options,
    address: 'https://todo.example.com/admin',
    now: NOW,
    ago: () => 'a while ago',
    ...change,
    server: { version: '1', started_at: NOW - 9 * DAY, database: 'SQLite', database_bytes: 1e6, disk: [5e10, 1e11], public_url: 'https://todo.example.com', password_login: true, sso: null, webhooks: true, secret_key: 'file', mail: { host: 'mail.example.com', from: 'todo@example.com', problem: null }, ...change.server },
  }
}
const level = (name: string, change?: Parameters<typeof found>[0]) => checkHealth(found(change)).find((check) => check.name === name)?.level

test('is calm when there is nothing to do', () => {
  expect(checkHealth(found()).map(({ name, level }) => [name, level])).toEqual(['Backups', 'Connection', 'Address', 'Storage', 'Email'].map((name) => [name, 'good']))
})

test('notices backups that are missing, old or failed', () => {
  const [job] = found().jobs
  expect(level('Backups', { backups: [] })).toBe('bad')
  expect(level('Backups', { backups: [], server: { started_at: NOW - 60_000 } }), 'it just started').toBe('note')
  expect(level('Backups', { backups: [{ name: 'a', bytes: 1, at: NOW - 3 * DAY }] })).toBe('bad')
  expect(level('Backups', { backups: [{ name: 'a', bytes: 1, at: NOW - 3 * DAY }], options: { backup_days: 7 } as Options })).toBe('good')
  expect(level('Backups', { options: { backup_days: 0 } as Options })).toBe('bad')
  expect(level('Backups', { jobs: [{ ...job, last: { ...job.last!, failed: true } }] })).toBe('bad')
  expect(level('Backups', { jobs: [{ ...job, available: false }] })).toBe('bad')
})

test('compares the address with how the page is opened', () => {
  const at = (address: string, public_url: string) => [level('Connection', { address, server: { public_url } }), level('Address', { address, server: { public_url } })]
  expect(at('http://192.168.1.5:8080/', 'http://192.168.1.5:8080')).toEqual(['bad', 'good'])
  expect(at('https://todo.example.com/', 'http://localhost:8080')).toEqual(['good', 'bad'])
  expect(at('https://todo.example.com/', 'https://TODO.example.com/')).toEqual(['good', 'good'])
  // To try it out, or from the server itself.
  expect(at('http://localhost:8080/', 'http://localhost:8080')).toEqual(['good', 'good'])
  expect(at('http://localhost:8080/', 'https://todo.example.com')).toEqual(['good', 'note'])
  expect(at('http://localhost:8080/', 'http://todo.example.com')).toEqual(['note', 'note'])
  expect(at('https://todo.example.com/', 'not an address')).toEqual(['good', 'bad'])
})

test('puts what needs attention first', () => {
  const checks = checkHealth(found({ server: { disk: [1e8, 1e11], mail: null } }))
  expect(checks.map(({ name }) => name).slice(0, 2)).toEqual(['Storage', 'Email'])
  expect(level('Storage', { server: { disk: [1e10, 1e11], database_bytes: 6e9 } }), 'no room for a backup').toBe('bad')
  expect(checkHealth(found()).find(({ name }) => name === 'Email')?.text).toBe('Sent from todo@example.com through mail.example.com')
  expect(level('Email', { server: { mail: { host: 'a', from: 'todo@example.com', problem: { at: 1, message: 'No' } } } })).toBe('bad')
  expect(level('Secret key')).toBeUndefined()
  expect(level('Secret key', { server: { secret_key: 'missing' } })).toBe('note')
  expect(level('Administrators', { counts: { users: 2, admins: 1 } as Found['counts'] })).toBe('note')
})
