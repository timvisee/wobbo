import type { Page } from '@playwright/test'
import { PRESETS } from '../src/lib/appearance'
import { expect, newPerson, test, type App } from './app'

const look = async (app: App, name: string) => (await app.state()).projects.find((project) => project.name === name)?.look ?? null
const background = (app: App) => app.page.locator('main').evaluate((main) => getComputedStyle(main).backgroundColor)

/** A picture with a red top and a blue bottom. */
const picture = async (app: App, width = 2400, height = 1800) => {
  const url = await app.page.evaluate(([width, height]) => {
    const canvas = Object.assign(document.createElement('canvas'), { width, height })
    const context = canvas.getContext('2d')!
    context.fillStyle = '#c22'
    context.fillRect(0, 0, width, height / 2)
    context.fillStyle = '#22c'
    context.fillRect(0, height / 2, width, height / 2)
    return canvas.toDataURL('image/png')
  }, [width, height])
  return { name: 'beach.png', mimeType: 'image/png', buffer: Buffer.from(url.split(',')[1], 'base64') }
}

test('gives a project a look that everyone sees', async ({ app, browser }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  await app.addTask('Paint', { project_id: id })
  const { token } = await app.api('POST', `/projects/${id}/invites`)
  const bob = await newPerson(browser, app.url)
  await bob.signUp('Bob', 'bob@example.com', `/invite/${token}`).catch(() => {})
  await bob.api('POST', `/invites/${token}/accept`).catch(() => {})

  await app.open(`/project/${id}`, 'House')
  const plain = await background(app)
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Look…' }).click()
  // The page shows it right away, and forgets it after canceling.
  await dialog.getByRole('radio', { name: 'pink' }).check()
  await expect.poll(() => background(app)).not.toBe(plain)
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect.poll(() => background(app)).toBe(plain)
  expect(await look(app, 'House')).toBe(null)

  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Look…' }).click()
  await dialog.getByRole('radio', { name: 'pink' }).check()
  await dialog.getByTitle('Hills').click()
  await dialog.getByRole('button', { name: '🏡' }).click()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look).toMatchObject({ tint: 'pink', header: 'hills', emoji: '🏡' })
  await expect(page.locator('main .header svg')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'House', level: 1 })).toBeVisible()

  // Bob sees it, and can turn it off for himself.
  await bob.open(`/project/${id}`, 'House')
  await expect(bob.page.locator('main .header svg')).toBeVisible()
  await expect(bob.page.getByRole('link', { name: 'House' }).first()).toContainText('🏡')
  await bob.open('/settings', 'Settings')
  await bob.page.getByLabel('Show the look of projects').uncheck()
  await bob.open(`/project/${id}`, 'House')
  await expect(bob.page.locator('main .header')).toHaveCount(0)
  expect(await background(bob)).toBe(plain)

  await app.undo()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look).toBe(null)
  await expect(page.locator('main .header')).toHaveCount(0)
  await bob.page.context().close()
})

test('has another look for one person', async ({ app, browser }) => {
  const { dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  await app.api('PUT', `/projects/${id}/look`, { look: { tint: 'pink', header: 'hills' } })
  const { token } = await app.api('POST', `/projects/${id}/invites`)
  const bob = await newPerson(browser, app.url)
  await bob.signUp('Bob', 'bob@example.com', `/invite/${token}`).catch(() => {})
  await bob.api('POST', `/invites/${token}/accept`).catch(() => {})
  const edit = async (someone: App) => {
    await someone.page.getByLabel('Project actions').click()
    await someone.page.getByRole('button', { name: 'Look…' }).click()
  }
  const mine = async (someone: App) => {
    const { look, own_look, shared_look } = (await someone.state()).projects.find((project) => project.id === id)!
    return [look?.tint ?? null, !!own_look, shared_look?.tint ?? null]
  }

  await bob.open(`/project/${id}`, 'House')
  await edit(bob)
  await expect(bob.dialog.getByText('Only you see this look.')).toBeVisible()
  await expect(bob.dialog.getByRole('radio', { name: 'Everyone' })).toHaveCount(0)
  await bob.dialog.getByRole('radio', { name: 'teal' }).check()
  await bob.dialog.getByLabel('Choose a picture').setInputFiles(await picture(bob, 400, 300))
  await expect(bob.dialog.getByLabel('Your picture')).toBeChecked()
  await bob.dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => mine(bob)).toEqual(['teal', true, 'pink'])
  await expect(bob.page.locator('main .header img')).toBeVisible()
  expect(await mine(app)).toEqual(['pink', false, null])

  // Undo, and back to that of the others.
  await bob.undo()
  await expect.poll(() => mine(bob)).toEqual(['pink', false, null])
  await expect(bob.page.locator('main .header svg')).toBeVisible()
  await edit(bob)
  await bob.dialog.getByRole('radio', { name: 'blue' }).check()
  await bob.dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => mine(bob)).toEqual(['blue', true, 'pink'])
  await edit(bob)
  await bob.dialog.getByRole('button', { name: 'Use the same as others' }).click()
  await bob.dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => mine(bob)).toEqual(['pink', false, null])

  // The owner can choose, and what was changed already stays.
  await app.open(`/project/${id}`, 'House')
  await edit(app)
  await dialog.getByRole('radio', { name: 'red', exact: true }).check()
  await dialog.getByRole('radio', { name: 'Only me' }).check()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => mine(app)).toEqual(['red', true, 'pink'])
  await edit(app)
  await expect(dialog.getByRole('radio', { name: 'Only me' })).toBeChecked()
  await dialog.getByRole('radio', { name: 'Everyone' }).check()
  await expect(dialog.getByRole('radio', { name: 'pink' })).toBeChecked()
  await dialog.getByRole('radio', { name: 'blue' }).check()
  await dialog.screenshot({ path: 'test-results/own-look.png' })
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => mine(app)).toEqual(['blue', false, null])
  expect(await mine(bob)).toEqual(['blue', false, null])
  await app.undo()
  await expect.poll(() => mine(app)).toEqual(['red', true, 'pink'])
  await bob.page.context().close()
})

test('uses a picture, also without a connection', async ({ app, context, browserName }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'Trip', color: 'blue', layout: 'list' })
  await app.open(`/project/${id}`, 'Trip')
  const choose = async () => {
    await page.getByLabel('Project actions').click()
    await page.getByRole('button', { name: 'Look…' }).click()
  }
  await choose()
  await dialog.getByLabel('Choose a picture').setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('hello') })
  await expect(dialog.getByRole('alert')).toContainText("can’t be used")
  await dialog.getByLabel('Choose a picture').setInputFiles(await picture(app))
  await expect(dialog.getByRole('radio', { name: 'Your picture' })).toBeChecked()
  await expect(dialog.getByRole('alert')).toHaveCount(0)
  await dialog.getByLabel('Which part to show').fill('10')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look).toMatchObject({ header: 'image', position: 10 })
  const first = (await look(app, 'Trip'))!.image!

  // What is stored is smaller, and shows the part that was chosen.
  const image = page.locator('main .header img')
  const size = () => image.evaluate(async (image: HTMLImageElement) => { await image.decode(); return [image.naturalWidth, image.naturalHeight] })
  await expect(image).toBeVisible()
  expect(await size()).toEqual([1600, 1200])

  // It is kept, so that it is there without a connection.
  await page.reload()
  await expect(image).toBeVisible()
  if (browserName === 'chromium') {
    await expect.poll(() => page.evaluate(async () => (await (await caches.open('app')).keys()).length)).toBeGreaterThanOrEqual(5)
    // The app stores what it knows a moment after it changes.
    await expect.poll(() => page.evaluate(() => new Promise((done) => {
      const open = indexedDB.open('wobbo')
      open.onsuccess = () => {
        const data = open.result.transaction('values').objectStore('values').get('data')
        data.onsuccess = () => { open.result.close(); done(data.result?.projects.some((project: { look?: unknown }) => project.look)) }
      }
    }))).toBe(true)
    await context.setOffline(true)
    await page.reload()
    await expect(image).toBeVisible()
    expect(await size()).toEqual([1600, 1200])
    await context.setOffline(false)
    await expect(page.getByText('Offline.')).toHaveCount(0, { timeout: 15_000 })
  }

  // Undoing brings the picture back, though the server no longer had it.
  await choose()
  await dialog.getByTitle('Waves').click()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look?.header).toBe('waves')
  expect(await page.evaluate((path) => fetch(path).then(({ status }) => status), `/api/projects/${id}/images/${first}`)).toBe(404)
  await app.undo()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look?.image).toBe(first)
  expect(await page.evaluate((path) => fetch(path).then(({ status }) => status), `/api/projects/${id}/images/${first}`)).toBe(200)

  // Nothing of it stays behind after signing out.
  const stored = () => page.evaluate(() => new Promise<string[]>((done) => {
    const open = indexedDB.open('wobbo')
    open.onsuccess = () => {
      const keys = open.result.transaction('values').objectStore('values').getAllKeys()
      keys.onsuccess = () => { open.result.close(); done(keys.result.map(String).filter((key) => key.startsWith('image:'))) }
    }
  }))
  await expect.poll(stored).toEqual(['image:' + first])
  await page.getByRole('button', { name: 'Anna' }).first().click()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByLabel('Password')).toBeVisible()
  expect(await stored()).toEqual([])
})

/** Colors in a project with too little contrast. */
const hardToRead = (page: Page, theme: string) => page.evaluate((theme) => {
  const before = document.documentElement.dataset.theme
  document.documentElement.dataset.theme = theme
  const context = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })!
  const probe = document.querySelector('main')!.appendChild(document.createElement('i'))
  const light = (name: string) => {
    probe.style.color = `var(${name})`
    context.fillStyle = getComputedStyle(probe).color
    context.fillRect(0, 0, 1, 1)
    const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((value) => (value / 255 <= 0.04045 ? value / 255 / 12.92 : ((value / 255 + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  const contrast = (a: string, b: string) => { const [low, high] = [light(a), light(b)].sort((a, b) => a - b); return (high + 0.05) / (low + 0.05) }
  const found = []
  for (const behind of ['--bg', '--bg-row', '--bg-column']) {
    for (const [text, least] of [['--text', 7], ['--muted', 4.5], ['--accent', 4.3], ['--danger', 4], ['--soon', 3]] as const) {
      const ratio = contrast(text, behind)
      if (ratio < least) found.push(`${text} on ${behind}: ${ratio.toFixed(2)}`)
    }
  }
  probe.remove()
  if (before) document.documentElement.dataset.theme = before
  else delete document.documentElement.dataset.theme
  return found
}, theme)

test('keeps text readable on every background', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Colors', color: 'blue', layout: 'list' })
  await app.open(`/project/${id}`, 'Colors')
  for (const tint of ['gray', 'red', 'orange', 'yellow', 'green', 'teal', 'blue', 'purple', 'pink', 'brown']) {
    await app.api('PUT', `/projects/${id}/look`, { look: { tint } })
    await expect(page.locator('main')).toHaveAttribute('data-tint', tint)
    for (const theme of ['light', 'dark']) {
      const low = await hardToRead(page, theme)
      expect.soft(low, `${tint}, ${theme}`).toEqual([])
    }
  }
})

test('goes together with personal colors', async ({ app }) => {
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  await app.addTask('Paint', { project_id: id })
  await app.api('PUT', `/projects/${id}/look`, { look: { tint: 'green' } })
  // A dark background in light mode, which the tint has to follow.
  await app.api('PATCH', '/me', { settings: { look: { light: { background: '#101418', tasks: '#3a1f32' } } } })
  await app.open(`/project/${id}`, 'House')
  const brightness = (selector: string, property: string) => app.page.locator(selector).first().evaluate((element, property) => {
    const context = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d')!
    context.fillStyle = getComputedStyle(element).getPropertyValue(property)
    context.fillRect(0, 0, 1, 1)
    return [...context.getImageData(0, 0, 1, 1).data].slice(0, 3).reduce((a, b) => a + b) / 3
  }, property)
  await expect.poll(() => brightness('main', 'background-color')).toBeLessThan(80)
  expect(await brightness('main h1', 'color')).toBeGreaterThan(180)
  await expect(app.page.locator('main .task').first()).toHaveCSS('background-color', 'rgb(58, 31, 50)')

  // The ready-made looks, in both modes.
  for (const [name, look] of Object.entries(PRESETS)) {
    await app.api('PATCH', '/me', { settings: { look } })
    for (const theme of ['light', 'dark']) {
      await app.page.evaluate((theme) => localStorage.setItem('theme', theme), theme)
      await app.open(`/project/${id}`, 'House')
      await expect(app.page.locator('html')).toHaveAttribute('data-scheme', theme)
      expect.soft(await hardToRead(app.page, theme), `${name}, ${theme}`).toEqual([])
    }
  }
})

test('keeps what someone else changes in a project while its dialogs are open', async ({ app, browser }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  const { token } = await app.api('POST', `/projects/${id}/invites`)
  const bob = await newPerson(browser, app.url)
  await bob.signUp('Bob', 'bob@example.com', `/invite/${token}`).catch(() => {})
  await bob.api('POST', `/invites/${token}/accept`).catch(() => {})
  await app.api('PATCH', `/projects/${id}`, { members_edit: true })
  const shared = async () => {
    const { name, color, layout, look } = (await app.state()).projects.find((project) => project.id === id)!
    return [name, color, layout, look?.tint ?? null, look?.emoji ?? null]
  }

  await app.open(`/project/${id}`, 'House')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Edit', exact: true }).click()
  await bob.api('PATCH', `/projects/${id}`, { name: 'Villa', color: 'red' })
  await expect(page.locator('main h1')).toHaveText('Villa')
  await dialog.getByRole('button', { name: 'Board' }).click()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(shared).toEqual(['Villa', 'red', 'board', null, null])

  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Look…' }).click()
  await bob.api('PUT', `/projects/${id}/look`, { look: { emoji: '🎉' } })
  // The page shows what is chosen in the dialog, so wait for something else that came after it.
  await bob.api('POST', '/tasks', { content: 'Sweep', project_id: id })
  await expect(page.locator('main').getByText('Sweep')).toBeVisible()
  await dialog.getByRole('radio', { name: 'blue' }).check()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(shared).toEqual(['Villa', 'red', 'board', 'blue', '🎉'])

  // Nobody is left wondering where a task went.
  const task = await app.addTask('Paint', { project_id: id })
  await page.goto(`${app.url}/project/${id}?task=${task.id}`)
  await expect(dialog).toBeVisible()
  await bob.api('POST', `/tasks/${task.id}/complete`, { today: '2027-01-01' })
  await expect(page.getByText('“Paint” isn’t here anymore.')).toBeVisible()
  await expect(dialog).toHaveCount(0)
  await bob.page.context().close()
})
