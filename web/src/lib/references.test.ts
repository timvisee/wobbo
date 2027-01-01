import { expect, test, vi } from 'vitest'
import { linkTo, taskIn, withLinks } from './references'
import { inlineOf, plainOf } from './prose'

const here = 'https://todo.example.com'
vi.stubGlobal('location', { origin: here })

test('links have the name of a task, whatever is in it', () => {
  for (const name of ['Buy paint', 'Use *stars* and `code`', 'a_b_c ~~no~~', 'back\\slash']) {
    const link = linkTo({ id: 'x', name })
    expect(inlineOf(link)).toMatchObject([{ kind: 'link', url: `${here}/today?task=x` }])
    expect(plainOf(link)).toBe(name)
  }
  expect(plainOf(linkTo({ id: 'x', name: 'Call [Sam]' }))).toBe('Call (Sam)')
})

test('a description gets each link once', () => {
  const paint = { id: 'paint', name: 'Buy paint' }
  const link = linkTo(paint)
  expect(withLinks('', [paint])).toBe(link)
  expect(withLinks('Green\n', [paint])).toBe(`Green\n${link}`)
  expect(withLinks(`See ${link}`, [paint])).toBe(`See ${link}`)
  expect(withLinks('x'.repeat(19_990), [paint])).toBe('x'.repeat(19_990))
})

test('knows its own tasks', () => {
  expect(taskIn(`${here}/today?task=x`)).toBe('x')
  expect(taskIn(`${here}/today`)).toBeUndefined()
  expect(taskIn('https://elsewhere.example/today?task=x')).toBeUndefined()
})
