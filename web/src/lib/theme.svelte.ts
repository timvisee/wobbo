import { color } from './palette'
import { labelSettings, remembered } from './store.svelte'

export { color, COLORS } from './palette'

export type Theme = 'system' | 'light' | 'dark'
export const theme = remembered<Theme>('theme', 'system')

/** Shows the theme of the last visit, before anything else is known. */
export function applyTheme(next: Theme = theme.value) {
  if (theme.value !== next) theme.value = next
  document.documentElement.dataset.theme = next
}

export function chooseTheme(next: Theme) {
  localStorage.setItem('theme-chosen', 'yes')
  applyTheme(next)
}

/** Use the theme of the server, unless this person chose one. */
export function followTheme(usual: Theme) {
  // Before this was stored, anything but the default was a choice.
  const before = localStorage.getItem('theme-usual') ?? 'system'
  if (localStorage.getItem('theme-chosen') || theme.value !== before) return
  if (usual === before) return
  localStorage.setItem('theme-usual', usual)
  applyTheme(usual)
}

/** Dark or light enough to read, also for text. */
export function labelColor(name: string) {
  const settings = labelSettings(name)
  const mixed = (part: number) => `color-mix(in srgb, ${color(settings!.color)} ${part}%, var(--text))`
  return settings ? `light-dark(${mixed(62)}, ${mixed(74)})` : 'var(--accent)'
}

export { PRIORITY_NAMES } from './priorities'
export const priorityColor = (priority: number) => `var(--p${priority})`
