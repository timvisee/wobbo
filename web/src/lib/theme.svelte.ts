import { color } from './palette'
import { labelSettings, remembered } from './store.svelte'

export { color, COLORS } from './palette'

export type Theme = 'system' | 'light' | 'dark'
export const theme = remembered<Theme>('theme', 'system')

export function applyTheme(next: Theme = theme.value) {
  theme.value = next
  document.documentElement.dataset.theme = next
}


/** Dark or light enough to read, also for text. */
export function labelColor(name: string) {
  const settings = labelSettings(name)
  const mixed = (part: number) => `color-mix(in srgb, ${color(settings!.color)} ${part}%, var(--text))`
  return settings ? `light-dark(${mixed(62)}, ${mixed(74)})` : 'var(--accent)'
}

export { PRIORITY_NAMES } from './priorities'
export const priorityColor = (priority: number) => `var(--p${priority})`
