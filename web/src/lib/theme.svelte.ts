import { labelSettings, remembered } from './store.svelte'

export type Theme = 'system' | 'light' | 'dark'
export const theme = remembered<Theme>('theme', 'system')

export function applyTheme(next: Theme = theme.value) {
  theme.value = next
  document.documentElement.dataset.theme = next
}

export const COLORS = {
  gray: '#8a9099',
  red: '#d5484a',
  orange: '#e07b2e',
  yellow: '#d3a11b',
  green: '#4f9d4a',
  teal: '#26968a',
  blue: '#3f83d6',
  purple: '#8a63cf',
  pink: '#cf5a9b',
  brown: '#96694c',
}
export const color = (name: string) => COLORS[name as keyof typeof COLORS] ?? COLORS.gray

/** Dark or light enough to read, also for text. */
export function labelColor(name: string) {
  const settings = labelSettings(name)
  const mixed = (part: number) => `color-mix(in srgb, ${color(settings!.color)} ${part}%, var(--text))`
  return settings ? `light-dark(${mixed(62)}, ${mixed(74)})` : 'var(--accent)'
}

export const PRIORITY_NAMES = ['', 'Urgent', 'High', 'Medium', 'None']
export const priorityColor = (priority: number) => `var(--p${priority})`
