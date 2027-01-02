import type { ACCENTS } from './settings.svelte'
import type { Look } from './looks'
import type { Settings } from './settings.svelte'
import type { TemplateData } from './templates'
import type { View } from './views'

export interface User {
  id: string
  email: string
  name: string
  is_admin: boolean
  has_password: boolean
  has_sso: boolean
  has_calendar: boolean
  /** Signing in with the password takes a code too. */
  two_step: boolean
  created_at: number
  /** When a demo account is deleted. Nothing for others. */
  demo_until?: number | null
  /** See `settings()`, which fills in the defaults. */
  settings?: Partial<Settings>
}

export interface Member {
  id: string
  name: string
  email: string
  /** Can't sign in. */
  disabled?: true
}

export interface Project {
  id: string
  owner_id: string
  name: string
  color: string
  is_inbox: boolean
  archived: boolean
  position: number
  favorite: boolean
  layout: 'list' | 'board'
  /** What the user changed about how it's shown, see `views.ts`. */
  view?: Partial<View>
  /** The same for everyone in it. */
  look?: Look | null
  /** Whether everyone in it can change the name, color and look. */
  members_edit?: boolean
  /** Set while it is only there to change a template, see `template-actions.svelte.ts`. */
  editing?: { template: string; day: string; given?: import('./templates').Given } | null
  /** What only this user calls it. That is in `name` then, and what others see in `shared_name`. */
  own_name?: string | null
  own_color?: string | null
  /** Whether `look` is only for this user, and what it is for the others then. */
  own_look?: boolean
  shared_look?: Look | null
  shared_name?: string
  shared_color?: string
}

export interface Section {
  id: string
  project_id: string
  name: string
  position: number
  /** Leaves it and its tasks out, like an archived project. */
  archived?: boolean
}

/** Dates are `YYYY-MM-DD`, times are `HH:MM`, both in local time. */
export interface Schedule {
  due_date: string | null
  due_time: string | null
  recurrence: string | null
}

export interface Task extends Schedule {
  id: string
  project_id: string
  section_id: string | null
  parent_id: string | null
  content: string
  description: string
  /** From 1, most urgent, to 4. */
  priority: number
  assignee_id: string | null
  created_by: string | null
  position: number
  completed_at: number | null
  created_at: number
  /** Left out of lists before this day. */
  wait_until: string | null
  /** Left out of lists until this task in the same project is done. */
  waits_for: string | null
  labels: string[]
  comment_count: number
  /** Who take turns when it repeats, in order. The assignee is whose turn it is. */
  turns: string[]
  /** When it was last completed, also when it repeats. */
  last_done_at: number | null
  /** Who added it through a guest link. Empty if they didn't say. */
  guest_name: string | null
}

export interface Comment {
  id: string
  user_id: string | null
  user_name: string | null
  content: string
  created_at: number
}

export interface AuthInfo {
  needs_setup: boolean
  open_signup: boolean
  /** Whether new accounts start with a link in an email. */
  verify_email: boolean
  password_login: boolean
  /** Whether people can get a link by email. */
  forgot_password: boolean
  /** What people know the provider for single sign-on as. */
  sso: string | null
  sso_button: string | null
  /** Skip the sign in page. */
  sso_auto: boolean
  /** To sign out at the provider too. */
  sso_logout: string | null
  /** Visitors can open an account for a while, which could have this name. */
  demo?: { hours: number; name: string } | null
  /** Show only the demo, unless the address ends with `?sign-in`. */
  hide_sign_in?: boolean
  /** What administrators want visitors to read. */
  text: string
  /** A link to another website, unless empty. Older servers don't have it. */
  back_url?: string
  back_text?: string
  name: string
  theme: 'system' | 'light' | 'dark'
  accent: keyof typeof ACCENTS
  /** What people should know while it is closed for maintenance. */
  maintenance: string | null
}

/** What administrators chose for everyone. */
export interface Server {
  name: string
  /** Older copies don't have it. */
  version?: string
  announcement: string
  guest_links: boolean
  /** Whether people can sync with an account at another app. Older copies don't say. */
  account_sync?: boolean
  theme: 'system' | 'light' | 'dark'
  accent: keyof typeof ACCENTS
  keep_deleted_days: number
  /** Whether it can send email. Older copies don't say. */
  mail?: boolean
  maintenance: string | null
  /** What is wrong with the server. Only for administrators. */
  problems?: { name: string; title: string; detail: string; since: number }[]
}

/** Everything that is kept in the browser. */
/** How the user wants to see a label. */
export interface Label {
  name: string
  color: string
  favorite: boolean
}

/** A project or task to use again, see `templates.ts`. */
export interface Template {
  id: string
  name: string
  data: TemplateData
}

export interface Data {
  user: User | null
  projects: Project[]
  sections: Section[]
  /** Completed tasks that open ones have a link to. Older servers don't tell. */
  mentioned?: { id: string; content: string }[]
  /** Open tasks that others wait for, which this user can't see. */
  waits_elsewhere?: string[]
  /** By project. */
  members: Record<string, Member[]>
  tasks: Task[]
  /** Only those with settings, tasks can name others. */
  labels: Label[]
  templates: Template[]
  server: Server
  /** By task. */
  comments: Record<string, Comment[]>
  /** The task or project of each unread notification, at most 100. Missing in what older versions stored. */
  unread?: string[]
  /** Projects that are here twice. Missing in what older versions stored. */
  doubles?: Double[]
}

/** A project of the user that is the same as one of someone else. */
export interface Double {
  project_id: string
  other_id: string
  /** What the other is called, and who it is of. */
  name: string
  owner: string
}

/** How deep tasks can be nested, including the one at the top. */
export const MAX_LEVELS = 6
