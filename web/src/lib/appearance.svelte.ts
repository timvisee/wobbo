// Applies the look of the app to the page, see appearance.ts.

import { keep } from './keep'
import { applied, cleanLook, type Look, type Mode } from './appearance'
import { store } from './store.svelte'
import { theme } from './theme.svelte'

/** What is shown while choosing in the settings, before it is saved. */
export const preview = $state<{ look?: Look; mode?: Mode }>({})

const system = matchMedia('(prefers-color-scheme: dark)')
let systemDark = $state(system.matches)
system.addEventListener('change', () => (systemDark = system.matches))

export const usualMode = (): Mode => (theme.value === 'system' ? (systemDark ? 'dark' : 'light') : theme.value)
export const currentMode = (): Mode => preview.mode ?? usualMode()

export const savedLook = () => cleanLook((store.user?.settings as { look?: unknown } | undefined)?.look)

export function applyLook(accent: string, darkSidebar: boolean) {
  const root = document.documentElement
  const look = preview.look ?? savedLook()
  const { style, data } = applied(look, currentMode(), accent, darkSidebar)
  if (preview.mode) data.scheme ??= preview.mode
  for (const name of [...root.style]) if (!(name in style)) root.style.removeProperty(name)
  for (const [name, value] of Object.entries(style)) root.style.setProperty(name, value)
  for (const name of ['scheme', 'side', 'tasks', 'density', 'style']) if (!(name in data)) delete root.dataset[name]
  Object.assign(root.dataset, data)

  // For public/look.js, which applies this before the page shows the next time.
  if (preview.look || preview.mode) return
  const both = JSON.stringify({ light: applied(look, 'light', accent, darkSidebar), dark: applied(look, 'dark', accent) })
  if (localStorage.getItem('look') !== both) keep('look', both)
}
