import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'

test('the manifest for the dark theme only has other colors', () => {
  const read = (name: string) => JSON.parse(readFileSync(new URL(`../../public/${name}`, import.meta.url), 'utf8'))
  const light = read('manifest.webmanifest'), dark = read('manifest-dark.webmanifest')
  expect(dark.theme_color).not.toBe(light.theme_color)
  expect(dark).toEqual({ ...light, theme_color: dark.theme_color, background_color: dark.background_color })
})
