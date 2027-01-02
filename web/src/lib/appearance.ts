// How someone wants the app to look, beyond the theme and accent. Only what is
// chosen is stored. All other colors are derived from that here, so that every
// page and dialog fits, and stays readable.

import { contrast, fromLch, isDark, isHex, mix, readable, toLch } from './color'

export type Mode = 'light' | 'dark'
export const COLOR_NAMES = { background: 'Background', sidebar: 'Sidebar', tasks: 'Tasks', text: 'Text', accent: 'Accent' }
export type ColorKey = keyof typeof COLOR_NAMES
export type Colors = Partial<Record<ColorKey, string>>

/** Of priorities and dates. One color for light and dark, as a shade that can be read is used. */
export const SIGNAL_NAMES = { p1: 'Urgent', p2: 'High', p3: 'Medium', overdue: 'Overdue', today: 'Today', tomorrow: 'Tomorrow' }
export type SignalKey = keyof typeof SIGNAL_NAMES
export type Signals = Partial<Record<SignalKey, string>>
export const SIGNAL_SETS: Record<string, Signals> = {
  Calm: { p1: '#b0605c', p2: '#a98350', p3: '#64849f', overdue: '#b0605c', today: '#4f7f6c', tomorrow: '#74797f' },
  Bright: { p1: '#e3002b', p2: '#ff7a00', p3: '#0a7cff', overdue: '#e3002b', today: '#00934a', tomorrow: '#8a3ffc' },
  'Easy to tell apart': { p1: '#d55e00', p2: '#e69f00', p3: '#0072b2', overdue: '#d55e00', today: '#0072b2', tomorrow: '#a8568a' },
}

/** All but the first come with the app, see fonts.css. */
export const FONTS = {
  system: { name: 'Standard', kind: 'Of your device', stack: 'system-ui, sans-serif' },
  inter: { name: 'Inter', kind: 'Modern', stack: "'Inter Variable', system-ui, sans-serif" },
  rounded: { name: 'Nunito', kind: 'Rounded', stack: "'Nunito Variable', ui-rounded, system-ui, sans-serif" },
  serif: { name: 'Merriweather', kind: 'Serif', stack: "'Merriweather Variable', ui-serif, Georgia, serif" },
  literata: { name: 'Literata', kind: 'Like a book', stack: "'Literata Variable', ui-serif, Georgia, serif" },
  legible: { name: 'Atkinson', kind: 'Easy to read', stack: "'Atkinson Hyperlegible Next Variable', Verdana, sans-serif" },
  mono: { name: 'JetBrains Mono', kind: 'Typewriter', stack: "'JetBrains Mono Variable', ui-monospace, monospace" },
}
export const SIZES = { small: 0.92, normal: 1, large: 1.1, larger: 1.22, largest: 1.35 }
export const CORNERS = { square: 0, normal: 1, round: 1.8 }

export interface Look {
  light?: Colors
  dark?: Colors
  signals?: Signals
  font?: keyof typeof FONTS
  size?: keyof typeof SIZES
  corners?: keyof typeof CORNERS
  density?: 'compact' | 'roomy'
  /** How tasks in a list are set apart, with lines by default. */
  style?: 'plain' | 'cards'
}

export const PRESETS: Record<string, Look> = {
  Paper: { light: { background: '#fbf8f1', sidebar: '#f1ebdf', text: '#33302a', accent: '#8a4b2a' }, dark: { background: '#24211c', sidebar: '#1d1a16', text: '#ebe5d9', accent: '#e0a884' }, font: 'serif' },
  Sepia: { light: { background: '#f3e7cf', sidebar: '#e8d8b8', tasks: '#faf1de', text: '#4a3621', accent: '#8b4a12' }, dark: { background: '#2b2116', sidebar: '#231a10', tasks: '#382b1d', text: '#ecdcc0', accent: '#e3aa67' }, style: 'cards' },
  Midnight: { light: { background: '#f3f6fd', sidebar: '#16203a', text: '#1b2440', accent: '#3a55c4' }, dark: { background: '#0c1222', sidebar: '#080c18', tasks: '#141c33', text: '#dbe3f7', accent: '#93aaff' } },
  Bubblegum: { light: { background: '#fff3f8', sidebar: '#ffe2ee', tasks: '#ffffff', text: '#47203a', accent: '#c02a78' }, dark: { background: '#2a1524', sidebar: '#21101c', tasks: '#3a1f32', text: '#f8dfec', accent: '#ff96c5' }, font: 'rounded', corners: 'round', style: 'cards' },
  'High contrast': { light: { background: '#ffffff', sidebar: '#ffffff', text: '#000000', accent: '#0b2fb0' }, dark: { background: '#000000', sidebar: '#000000', text: '#ffffff', accent: '#ffe04a' }, font: 'legible' },
}

const pick = <T extends object>(options: T, value: unknown) =>
  typeof value === 'string' && Object.hasOwn(options, value) ? (value as keyof T & string) : undefined

/** Keeps what is valid, as this may come from another version or from someone else. */
export function cleanLook(input: unknown): Look {
  if (!input || typeof input !== 'object') return {}
  const from = input as Record<string, unknown>
  const colors = (value: unknown, names: object = COLOR_NAMES) => {
    const entries = Object.keys(names).map((key) => [key, (value as Record<string, unknown> | undefined)?.[key]])
    const valid = entries.filter(([, color]) => isHex(color)).map(([key, color]) => [key, (color as string).toLowerCase()])
    return valid.length ? (Object.fromEntries(valid) as Colors) : undefined
  }
  const normal = <T extends string>(value: T | undefined, usual: string) => (value === usual ? undefined : value)
  const look: Look = {
    light: colors(from.light),
    dark: colors(from.dark),
    signals: colors(from.signals, SIGNAL_NAMES) as Signals | undefined,
    font: normal(pick(FONTS, from.font), 'system') as Look['font'],
    size: normal(pick(SIZES, from.size), 'normal') as Look['size'],
    corners: normal(pick(CORNERS, from.corners), 'normal') as Look['corners'],
    density: pick({ compact: 1, roomy: 1 }, from.density),
    style: pick({ plain: 1, cards: 1 }, from.style),
  }
  return Object.fromEntries(Object.entries(look).filter(([, value]) => value !== undefined))
}

/** Something for light mode that fits a color chosen for dark mode, or the other way around. */
function translate(key: ColorKey, color: string, mode: Mode) {
  const [l, c, h] = toLch(color)
  const dark = mode === 'dark'
  if (key === 'accent') return fromLch([dark ? Math.max(l, 0.76) : Math.min(l, 0.5), c, h])
  if (key === 'text') return l > 0.6 === dark ? color : fromLch([dark ? 0.93 : 0.27, Math.min(c, 0.05), h])
  if (l < 0.6 === dark) return color
  // Tasks stand out by being lighter than what is around them.
  return dark
    ? fromLch([key === 'tasks' ? 0.31 : Math.min(0.3, 0.19 + (1 - l) * 0.4), Math.min(c, 0.045), h])
    : fromLch([Math.max(0.9, 0.985 - l * 0.12), Math.min(c, 0.035), h])
}

/** What applies in this mode. Follows the other mode for what isn't chosen. */
export function colorsFor(look: Look, mode: Mode): Colors {
  const other = look[mode === 'light' ? 'dark' : 'light'] ?? {}
  const colors: Colors = {}
  for (const key of Object.keys(COLOR_NAMES) as ColorKey[]) {
    const color = look[mode]?.[key] ?? (other[key] && translate(key, other[key], mode))
    if (color) colors[key] = color
  }
  return colors
}

// The same as in app.css, for light and for dark.
// `fill` is for buttons, if what can be read as text looks different.
const ACCENT_COLORS: Record<string, { hue: number; tint: number; light: string; dark: string; fill?: string }> = {
  green: { hue: 62, tint: 1.6, light: '#4c6b35', dark: '#a9c98a' },
  apricot: { hue: 62, tint: 1.6, light: '#784b2e', dark: '#ffb27d', fill: '#ffa566' },
  blue: { hue: 254, tint: 1, light: '#2766b8', dark: '#7fb2f0' },
  violet: { hue: 298, tint: 1, light: '#6d4bb5', dark: '#b39bea' },
  rose: { hue: 357, tint: 1, light: '#b03468', dark: '#ef93b7' },
  amber: { hue: 78, tint: 1, light: '#8f5a00', dark: '#e0b04f' },
  slate: { hue: 250, tint: 0.6, light: '#4a5866', dark: '#aebccb' },
}
const SIGNALS = {
  danger: { light: '#ad2c30', dark: '#f08482', least: 4.5 },
  soon: { light: '#8a5a00', dark: '#dfb45c', least: 4.5 },
  p1: { light: '#cf3e40', dark: '#f07b79', least: 3 },
  p2: { light: '#d2701f', dark: '#f0a05c', least: 3 },
  p3: { light: '#3176c9', dark: '#7bb0ee', least: 3 },
}
/** Below this the chosen color is not used as it is, so nobody gets stuck. */
const LEAST_TEXT = 3
const LEAST_ACCENT = 1.6

const modeOf = (background: string): Mode => (isDark(background) ? 'dark' : 'light')
const onAccent = (accent: string) => (isDark(accent) ? '#ffffff' : fromLch([0.2, 0.03, toLch(accent)[2]]))

/** Those that someone chose, in a shade that can be read here. Priorities are circles and flags, and dates are text. */
const signalsOn = (background: string, signals: Signals = {}) =>
  Object.fromEntries(Object.entries(signals).map(([name, color]) => [name, readable(color, background, name.startsWith('p') ? 3 : 4.5)])) as Signals

/** All colors for whatever is on a background. */
function surface(background: string, text: string | undefined, accent: string, fill: string, chosen?: Signals) {
  const mode = modeOf(background)
  const dark = mode === 'dark'
  const [l, c, h] = toLch(background)
  const ink = text ?? readable(fromLch([dark ? 0.93 : 0.256, Math.min(c, 0.02), h]), background, 4.5)
  const toward = (part: number) => mix(background, ink, part)
  // On black, small steps can't be seen.
  const lift = dark ? Math.max(0, 0.2 - l) * 0.7 : 0
  const raised = fromLch([Math.min(1, l + (dark ? 0.045 + lift : 0.03)), c, h])
  const side = dark ? fromLch([Math.max(0, l - 0.022), c, h]) : toward(0.035)
  const hover = toward(lift + (dark ? 0.12 : 0.08))
  // Someone who chose black on white wants clear lines too.
  const strong = contrast(ink, background) > 20
  const least = strong ? 7 : 4.5
  let part = dark ? 0.68 : 0.62
  while (part < 1 && Math.min(...[background, side, raised, hover].map((under) => contrast(toward(part), under))) < least) part += 0.04
  const muted = toward(Math.min(1, part))
  // Has text in both of these on it.
  let soft = 0.17 + lift
  while (soft > 0.08 && Math.min(contrast(accent, mix(background, accent, soft)), contrast(muted, mix(background, accent, soft))) < 4.5) soft -= 0.01
  const signals = Object.fromEntries(Object.entries(SIGNALS).map(([name, signal]) => [name, readable(signal[mode], background, signal.least)])) as Record<keyof typeof SIGNALS, string>
  return {
    bg: background,
    'bg-side': side,
    'bg-raised': raised,
    'bg-hover': hover,
    'bg-row': toward(lift + (dark ? 0.04 : 0.03)),
    'bg-column': toward(lift + 0.038),
    text: ink,
    muted,
    line: toward(strong ? 0.4 : lift + (dark ? 0.16 : 0.115)),
    'line-soft': toward(strong ? 0.28 : lift + (dark ? 0.1 : 0.07)),
    accent,
    'accent-soft': mix(background, accent, soft),
    fill,
    'on-accent': onAccent(fill),
    today: readable(accent, background, 4.5),
    p4: toward(0.48),
    ...signals,
    overdue: signals.danger,
    tomorrow: signals.soon,
    ...signalsOn(background, chosen),
  }
}

export interface Applied {
  /** CSS properties and data attributes for the whole page. */
  style: Record<string, string>
  data: Record<string, string>
}

/** The background, text and accent that are shown, and what was chosen for them. */
function main(look: Look, mode: Mode, accentName: string) {
  const colors = colorsFor(look, mode)
  const named = ACCENT_COLORS[accentName] ?? ACCENT_COLORS.green
  const background = colors.background ?? (mode === 'light' ? '#ffffff' : fromLch([0.235, 0.0094 * named.tint, named.hue]))
  const text = colors.text && readable(colors.text, background, LEAST_TEXT)
  const accentOn = (surface: string, least: number) => readable(colors.accent ?? named[modeOf(surface)], surface, least)
  const fillOn = (surface: string, accent: string) => (!colors.accent && named.fill && modeOf(surface) === 'light' ? readable(named.fill, surface, LEAST_ACCENT) : accent)
  const accent = accentOn(background, colors.accent ? LEAST_ACCENT : 3)
  return { colors, background, text, accentOn, fillOn, accent, fill: fillOn(background, accent) }
}

/** Turns a look into CSS. Without anything chosen it leaves everything to app.css. */
export function applied(look: Look, mode: Mode, accentName: string, darkSidebar = false): Applied {
  const { colors, background, text, accentOn, fillOn, accent, fill } = main(look, mode, accentName)
  // Unless they chose a color for it, or a dark background for everything.
  if (darkSidebar && mode === 'light' && !colors.sidebar && modeOf(background) === 'light') {
    const [, chroma, hue] = toLch(accent)
    colors.sidebar = fromLch([0.27, Math.min(0.028, chroma / 3), hue])
  }
  const style: Record<string, string> = {}
  const data: Record<string, string> = { accent: accentName }
  const set = (prefix: string, values: Record<string, string>) => {
    for (const [name, value] of Object.entries(values)) style[`--${prefix}${name}`] = value
  }

  if (colors.accent) {
    const [, chroma, hue] = toLch(accent)
    set('', { hue: hue.toFixed(0), tint: Math.min(1, chroma / 0.06).toFixed(2), accent, fill, 'on-accent': onAccent(fill) })
  }
  if (colors.background || colors.text) {
    set('', surface(background, text, accent, fill, look.signals))
    data.scheme = modeOf(background)
  } else set('', signalsOn(background, look.signals) as Record<string, string>)
  for (const [key, prefix] of [['sidebar', 'side'], ['tasks', 'task']] as const) {
    const color = colors[key]
    if (!color) continue
    // Text that can't be read here is only for the rest of the page.
    const usable = text && contrast(text, color) >= 4.5 ? text : undefined
    // Stands out a bit more than needed, as it is also used on a shade of itself.
    const shade = accentOn(color, 5.3)
    set(`${prefix}-`, surface(color, usable, shade, fillOn(color, shade), look.signals))
    data[key === 'sidebar' ? 'side' : 'tasks'] = modeOf(color)
  }

  if (look.font) style['--font'] = FONTS[look.font].stack
  if (look.size) style['--text-size'] = String(SIZES[look.size])
  if (look.corners) style['--round'] = String(CORNERS[look.corners])
  if (look.density) data.density = look.density
  if (look.style) data.style = look.style
  return { style, data }
}

/** The colors to start from when choosing one. */
export function shownColors(look: Look, mode: Mode, accentName: string): Record<ColorKey, string> {
  const { colors, background, text, accent, fill } = main(look, mode, accentName)
  const all = surface(background, text, accent, fill)
  return { background, sidebar: colors.sidebar ?? all['bg-side'], tasks: colors.tasks ?? background, text: colors.text ?? all.text, accent: colors.accent ?? accent }
}

/** What priorities and dates look like now. */
export function shownSignals(look: Look, mode: Mode, accentName: string): Record<SignalKey, string> {
  const { background, text, accent, fill } = main(look, mode, accentName)
  const { p1, p2, p3, overdue, today, tomorrow } = surface(background, text, accent, fill, look.signals)
  return { p1, p2, p3, overdue, today, tomorrow }
}

export interface Problem {
  key: 'text' | 'accent'
  /** So hard to read that another shade is shown already. */
  replaced: boolean
  fix: string
}

/** Colors that are hard to read, and what to use instead. */
export function problems(look: Look, mode: Mode, accentName: string): Problem[] {
  const { colors, background } = main(look, mode, accentName)
  const check = (key: Problem['key'], enough: number, least: number) => {
    const color = colors[key]
    if (!color || contrast(color, background) >= enough) return []
    return [{ key, replaced: contrast(color, background) < least, fix: readable(color, background, 4.5) }]
  }
  return [...check('text', 4.5, LEAST_TEXT), ...check('accent', 3, LEAST_ACCENT)]
}
