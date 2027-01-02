// Preferences that are part of the account, so they follow the user around. The
// server only stores them, everything about their meaning is here.

import { formatting } from './dates'
import type { Look } from './appearance'
import { isOn, type Feature, type FeatureSettings } from './features'
import { applyLook } from './appearance.svelte'
import { store } from './store.svelte'
import { followTheme } from './theme.svelte'
import { change } from './sync.svelte'
import type { View } from './views'

export const ACCENTS = {
  green: 'Green',
  apricot: 'Apricot',
  blue: 'Blue',
  violet: 'Violet',
  rose: 'Rose',
  amber: 'Amber',
  slate: 'Slate',
}

export interface Settings extends FeatureSettings {
  accent: keyof typeof ACCENTS
  /** Page to start on. */
  home: 'today' | 'upcoming' | 'inbox'
  /** 0 for Monday up to 6 for Sunday. */
  week_start: number
  time_format: 'auto' | '12' | '24'
  /** Number of tasks to complete on a day, or 0 for no goal. */
  goal: number
  /** Tells the API what "tomorrow" is. Follows the browser, not chosen. */
  timezone?: string
  /** Suggest to plan the day. */
  plan_hint: boolean
  /** Show the looks of projects. */
  looks: boolean
  /** Which subtasks are shown until someone folds or unfolds them: those in projects, all or none. */
  subtasks: 'projects' | 'shown' | 'folded'
  /** Whether sections start out folded. */
  fold_sections: boolean
  /** A dark sidebar next to a light page. */
  dark_sidebar: boolean
  /** Where projects show completed tasks, if they do: in their section or below everything. */
  completed_in: 'section' | 'below'
  /** Whether the help to get started was closed. */
  started?: boolean
  // What to send notifications about, see src/notify.rs.
  notify_due: boolean
  /** How many minutes before a task is due. */
  notify_before: number
  /** What to do today, at a time of the day. */
  notify_overview: boolean
  notify_overview_at: string
  notify_assigned: boolean
  notify_comments: boolean
  /** The day that this was put off. */
  plan_later?: string
  /** The last day that was planned, and the order of its tasks. */
  planned?: { date: string; ids: string[] }
  /** Own colors, font and such. */
  look?: Look
  /** How the user wants to see pages, apart from projects. */
  views?: Record<string, Partial<View>>
}

const DEFAULTS: Settings = { accent: 'green', home: 'today', week_start: 0, time_format: 'auto', goal: 5, plan_hint: true, looks: true, subtasks: 'projects', fold_sections: false, dark_sidebar: false, completed_in: 'section', notify_due: true, notify_before: 0, notify_overview: false, notify_overview_at: '08:00', notify_assigned: false, notify_comments: false }

/** The user's own, or else what is usual on this server. */
export const settings = (): Settings => ({ ...DEFAULTS, accent: usual().accent, ...store.user?.settings })
const usual = () => (store.user ? store.server : store.auth) ?? { accent: DEFAULTS.accent, theme: 'system' as const }

/** Whether the user has a feature turned on. */
export const uses = (feature: Feature) => isOn(store.user?.settings, feature)

/** Change some. Of `views`, only the pages that are given change. */
export function updateSettings(input: Partial<Settings>) {
  change('PATCH', '/me', { settings: input }, () => {
    const before = store.user!.settings
    const views = input.views && { views: { ...before?.views, ...input.views } }
    store.user!.settings = { ...before, ...input, ...views }
  }, 'your settings')
}

/** Let the server know where the user is. */
export function shareTimezone() {
  const { timeZone: timezone } = Intl.DateTimeFormat().resolvedOptions()
  if (timezone && timezone !== settings().timezone) updateSettings({ timezone })
}

/** Make the settings take effect, except for those that are read in place. */
export function applySettings() {
  // Until then the page looks like the last time, see public/look.js.
  if (!store.ready) return
  followTheme(usual().theme)
  const { accent, time_format, dark_sidebar } = settings()
  applyLook(accent, dark_sidebar)
  formatting.hour12 = time_format === 'auto' ? undefined : time_format === '12'
}
