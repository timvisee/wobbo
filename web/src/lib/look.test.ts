import { expect, test } from 'vitest'
import { contrast, fromLch, isDark, mix, readable, toLch } from './color'
import { applied, cleanLook, colorsFor, PRESETS, problems, type Look, type Mode } from './look'

const MODES: Mode[] = ['light', 'dark']
const COLORS = ['#ffffff', '#000000', '#808080', '#767676', '#ff0000', '#00ff00', '#0000ff', '#ffff00', '#f3e7cf', '#123456', '#c08050']

test('converts colors there and back', () => {
  for (const color of COLORS) expect(fromLch(toLch(color))).toBe(color)
  expect(contrast('#000000', '#ffffff')).toBeCloseTo(21)
  expect(mix('#ffffff', '#000000', 0)).toBe('#ffffff')
  expect(isDark('#123456')).toBe(true)
  expect(isDark('#ffff00')).toBe(false)
})

test('finds a readable shade, also in the middle', () => {
  for (const background of COLORS) for (const color of COLORS) expect(contrast(readable(color, background, 4.5), background)).toBeGreaterThanOrEqual(4.5)
  expect(readable('#000000', '#ffffff', 4.5)).toBe('#000000')
})

test('leaves the usual look alone', () => {
  expect(applied({}, 'dark', 'blue')).toEqual({ style: {}, data: { accent: 'blue' } })
  expect(problems({}, 'light', 'green')).toEqual([])
})

test('everything can be read on any background', () => {
  for (const mode of MODES) for (const color of COLORS) for (const text of [undefined, ...COLORS]) {
    const look: Look = { [mode]: { background: color, sidebar: color, tasks: color, text } }
    for (const each of MODES) {
      const { style } = applied(look, each, 'amber')
      expect(contrast(style['--text'], style['--bg']), `${text} on ${color} in ${each}`).toBeGreaterThanOrEqual(text ? 3 : 4.5)
      expect(contrast(style['--on-accent'], style['--accent'])).toBeGreaterThanOrEqual(4.5)
      expect(contrast(style['--danger'], style['--bg'])).toBeGreaterThanOrEqual(4.5)
      for (const on of ['side', 'task']) expect(contrast(style[`--${on}-text`], style[`--${on}-bg`])).toBeGreaterThanOrEqual(4.5)
      if (!text) for (const on of ['', 'side-', 'task-']) expect(contrast(style[`--${on}muted`], style[`--${on}bg`])).toBeGreaterThanOrEqual(4.4)
    }
  }
})

test('the other mode follows until it has its own', () => {
  const look: Look = { light: { background: '#f3e7cf', text: '#4a3621', accent: '#8b4a12' } }
  const dark = colorsFor(look, 'dark')
  expect(isDark(dark.background!)).toBe(true)
  expect(isDark(dark.text!)).toBe(false)
  expect(Math.abs(toLch(dark.background!)[2] - toLch('#f3e7cf')[2])).toBeLessThan(8)
  expect(colorsFor({ ...look, dark: { background: '#101010' } }, 'dark').background).toBe('#101010')
  expect(colorsFor(look, 'light')).toEqual(look.light)
})

test('a dark background in light mode uses the colors for dark', () => {
  const { style, data } = applied({ light: { background: '#202020', sidebar: '#ffffff' } }, 'light', 'green')
  expect(style['color-scheme']).toBe('dark')
  expect(style['--side-scheme']).toBe('light')
  expect(data).toHaveProperty('side')
})

test('warns about what is hard to read, and fixes it', () => {
  const look: Look = { light: { background: '#ffffff', text: '#999999', accent: '#ffee00' } }
  const found = problems(look, 'light', 'green')
  expect(found.map(({ key, replaced }) => [key, replaced])).toEqual([['text', true], ['accent', true]])
  const fixed = { light: { ...look.light, ...Object.fromEntries(found.map(({ key, fix }) => [key, fix])) } }
  expect(problems(fixed, 'light', 'green')).toEqual([])
  expect(problems({ light: { text: '#808080' } }, 'light', 'green')).toMatchObject([{ key: 'text', replaced: false }])
})

test('ready-made looks are valid and readable', () => {
  for (const look of Object.values(PRESETS)) {
    expect(cleanLook(look)).toEqual(look)
    for (const mode of MODES) expect(problems(look, mode, 'green')).toEqual([])
  }
})

test('only keeps what is valid', () => {
  expect(cleanLook(null)).toEqual({})
  expect(cleanLook('look')).toEqual({})
  expect(cleanLook({ light: { background: 'url(//x)', text: '#ABCDEF', other: '#000000' }, dark: 'red', font: 'constructor', size: 'normal', density: 'compact', style: 5 })).toEqual({ light: { text: '#abcdef' }, density: 'compact' })
})
