// Preferences that are part of the account, so they follow the user around. The
// server only stores them, everything about their meaning is here.

import { formatting } from './dates'
import { store } from './store.svelte'
import { change } from './sync.svelte'

export const ACCENTS = {
  green: 'Green',
  blue: 'Blue',
  violet: 'Violet',
  rose: 'Rose',
  amber: 'Amber',
  slate: 'Slate',
}

export interface Settings {
  accent: keyof typeof ACCENTS
  /** Page to start on. */
  home: 'today' | 'upcoming' | 'inbox'
  /** 0 for Monday up to 6 for Sunday. */
  week_start: number
  time_format: 'auto' | '12' | '24'
  /** Number of tasks to complete on a day, or 0 for no goal. */
  goal: number
}

const DEFAULTS: Settings = { accent: 'green', home: 'today', week_start: 0, time_format: 'auto', goal: 5 }

export const settings = (): Settings => ({ ...DEFAULTS, ...store.user?.settings })

export function updateSettings(input: Partial<Settings>) {
  change('PATCH', '/me', { settings: input }, () => {
    store.user!.settings = { ...store.user!.settings, ...input }
  }, 'your settings')
}

/** Make the settings take effect, except for those that are read in place. */
export function applySettings() {
  const { accent, time_format } = settings()
  document.documentElement.dataset.accent = accent
  formatting.hour12 = time_format === 'auto' ? undefined : time_format === '12'
}
