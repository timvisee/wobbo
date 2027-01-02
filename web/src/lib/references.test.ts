import { expect, test, vi } from 'vitest'
import { fitting, isPage, linkTo, taskIn, toTyped } from './references'
import { inlineOf, nameOf, plainOf } from './prose'
import { parse, recognized } from './quickadd'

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

test('a name goes to the field and back', () => {
  const tasks: Record<string, { content: string }> = { paint: { content: 'Buy **blue** paint' } }
  const context = { today: '2026-01-07', projectId: 'home', link: linkTo, tasks: () => [{ id: 'other', name: 'Buy blue paint', project_id: 'home' }] }
  const again = (content: string, edit = (text: string) => text) => {
    const { text, refs } = toTyped(content, (id) => tasks[id])
    return [text, parse(edit(text), { ...context, refs, ignored: recognized(text, { ...context, refs }) }).content]
  }
  const old = linkTo({ id: 'paint', name: 'Buy paint' }), link = linkTo({ id: 'paint', name: 'Buy blue paint' })
  // It has the name that the task has now. Another with the same name isn't meant.
  expect(again(`Ask Sam about ${old}, or not`)).toEqual(['Ask Sam about &Buy blue paint, or not', `Ask Sam about ${link}, or not`])
  expect(again(old, (text) => `${text} tomorrow`)).toEqual(['&Buy blue paint', link])
  // One that is gone keeps its name.
  const gone = linkTo({ id: 'gone', name: 'Sand *all* walls' })
  expect(again(`${gone} and ${old}`)).toEqual(['&Sand *all* walls and &Buy blue paint', `${gone} and ${link}`])
  expect(again(`**Wait** until ${old}`)).toEqual(['**Wait** until &Buy blue paint', `**Wait** until ${link}`])
  for (const text of ['See [this](https://elsewhere.example/today?task=x)', `(${link})`, 'Salt & pepper']) expect(again(text)).toEqual([text, text])
  expect(parse('Ask about &Buy blue paint today', context)).toMatchObject({ content: `Ask about ${linkTo({ id: 'other', name: 'Buy blue paint' })}`, due_date: '2026-01-07' })
  expect(fitting(`${'x'.repeat(1990)} ${link}`)).toBe(`${'x'.repeat(1990)} Buy blue paint`)
  expect(nameOf({ content: `**Ask** about ${link}` })).toBe('Ask about Buy blue paint')
})

test('knows its own pages', () => {
  for (const page of ['today', 'plan', 'project/a1']) expect(isPage(`${here}/${page}`)).toBe(true)
  for (const url of [here, `${here}/shared/x`, `${here}/admin`, `${here}/plan?x=1`, 'https://elsewhere.example/plan']) expect(isPage(url)).toBe(false)
})

test('knows its own tasks', () => {
  expect(taskIn(`${here}/today?task=x`)).toBe('x')
  expect(taskIn(`${here}/today`)).toBeUndefined()
  expect(taskIn('https://elsewhere.example/today?task=x')).toBeUndefined()
})
