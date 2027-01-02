// For the pages of administrators. These talk to the server directly, as they
// have to work while it is closed and changes to tasks are waiting.
import { api } from './api'
import { showError } from './toasts.svelte'

/** Resolves to undefined after showing a message when it fails. */
export async function ask<T = true>(method: string, path: string, body?: unknown): Promise<T | undefined> {
  try {
    return (await api<T>(method, path, body)) ?? (true as T)
  } catch (error) {
    showError(error)
  }
}

export interface Options {
  name: string
  announcement: string
  sign_in_text: string
  back_url: string
  back_text: string
  maintenance: boolean
  maintenance_message: string
  open_signup: boolean
  verify_email: boolean
  guest_links: boolean
  account_sync: boolean
  session_days: number
  max_wrong: number
  wait_minutes: number
  max_requests: number
  webhooks: 'off' | 'public' | 'admins' | 'everyone'
  theme: 'system' | 'light' | 'dark'
  accent: string
  max_projects: number
  max_tasks: number
  max_keys: number
  max_webhooks: number
  max_guest_links: number
  keep_deleted_days: number
  keep_activity_days: number
  keep_log_days: number
  backup_days: number
  keep_backups: number
  problem_emails: boolean
  problem_address: string
}
export interface ShownOptions { options: Options; defaults: Options; changed: (keyof Options)[] }

export interface Job {
  name: 'clean-up' | 'backup' | 'optimize' | 'webhooks' | 'sync'
  available: boolean
  running: boolean
  every_days: number
  last: { started_at: number; finished_at: number | null; failed: boolean; message: string } | null
}
export interface Backup { name: string; bytes: number; at: number }

export interface Account {
  id: string
  email: string
  name: string
  is_admin: boolean
  disabled: boolean
  has_sso: boolean
  two_step: boolean
  created_at: number
  /** When a demo account is deleted. */
  demo_until: number | null
  /** Someone in the examples of all demo accounts, who nobody can sign in as. */
  is_example: boolean
  last_active_at: number | null
  sessions: number
  projects: number
  open_tasks: number
  completed: number
}
export interface People { users: Account[]; /** Of everyone who matches. */ total: number; password_login: boolean; admin_by_group: boolean; /** Whether visitors can open demo accounts. */ demo: boolean }

const UNITS = ['bytes', 'kB', 'MB', 'GB', 'TB']
export function formatBytes(bytes: number): string {
  let unit = 0
  while (bytes >= 1000 && unit < UNITS.length - 1) {
    bytes /= 1000
    unit++
  }
  return `${bytes.toLocaleString(undefined, { maximumFractionDigits: unit > 1 && bytes < 100 ? 1 : 0 })} ${UNITS[unit]}`
}
