import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { expect, test } from 'vitest'
import { HEADERS, SOME_HEADERS, findHeaders, isDrawing } from './looks'

const folder = new URL('../headers/', import.meta.url)

test('every header has a drawing', () => {
  expect(readdirSync(folder).sort()).toEqual(HEADERS.map(({ name }) => `${name}.json`).sort())
  expect(SOME_HEADERS.every(isDrawing)).toBe(true)
  for (const { name } of HEADERS) {
    const shapes = JSON.parse(readFileSync(new URL(`${name}.json`, folder), 'utf8')) as [string, string][]
    expect(shapes.length, name).toBeGreaterThan(0)
    for (const [shade, path] of shapes) {
      expect(['near', 'mid', 'far', 'sky', 'paper', 'glow', 'pop']).toContain(shade)
      expect(path).toMatch(/^M[-\d.MLCSQTAZ ]+$/)
    }
  }
  expect(existsSync(new URL('hills.json', folder))).toBe(true)
})

test('finds headers by what they are about', () => {
  const find = (text: string) => findHeaders(text).map(({ name }) => name)
  expect(find('recipes')).toEqual(['kitchen'])
  expect(find('holiday sun')).toContain('beach')
  expect(find('pattern')).toContain('dots')
  expect(find('')).toHaveLength(HEADERS.length)
  expect(find('xyzzy')).toEqual([])
})
