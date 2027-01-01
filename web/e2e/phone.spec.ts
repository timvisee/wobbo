// Gestures, sheets and the installed app, on a phone.
import type { Locator } from '@playwright/test'
import { readFileSync } from 'node:fs'
import { App, day, expect, newPerson, test as base } from './app'

/** Moves a finger like a person does, in the way that the browser itself also scrolls by. */
class Phone extends App {
  async swipe(from: { x: number; y: number }, by: { x?: number; y?: number }, options: { hold?: number; during?: (move: (x: number, y: number) => Promise<unknown>) => Promise<unknown> } = {}) {
    const client = await this.page.context().newCDPSession(this.page)
    const send = (type: 'touchStart' | 'touchMove' | 'touchEnd', x = 0, y = 0) => client.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] })
    await send('touchStart', from.x, from.y)
    if (options.hold) await this.page.waitForTimeout(options.hold)
    for (let i = 1; i <= 10; i++) {
      await send('touchMove', from.x + ((by.x ?? 0) * i) / 10, from.y + ((by.y ?? 0) * i) / 10)
      await this.page.waitForTimeout(16)
    }
    await options.during?.((x, y) => send('touchMove', x, y))
    await send('touchEnd')
    await client.detach()
  }
  async middle(text: string) {
    const box = (await this.row(text).boundingBox())!
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  }
}

const test = base.extend<{ phone: Phone }>({
  phone: async ({ browser, server }, use) => {
    const { page } = await newPerson(browser, server.url, { viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true, locale: 'en-US', timezoneId: 'Europe/Amsterdam' })
    const phone = new Phone(page, server.url)
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    await phone.signUp()
    await use(phone)
    expect(errors, 'errors in the page').toEqual([])
    await page.context().close()
  },
})
test.skip(({ browserName }) => browserName !== 'chromium', 'only there fingers can be imitated')

async function withTasks(phone: Phone, ...names: string[]) {
  const today = await day(phone, 0)
  for (const name of names) await phone.addTask(name, { due_date: today })
  await phone.page.reload()
  await expect(phone.row(names[0])).toBeVisible()
}

test('swiping completes a task, and can be undone', async ({ phone }) => {
  await withTasks(phone, 'Sweep', 'Mop')
  await phone.swipe(await phone.middle('Sweep'), { x: 170 }, { during: () => expect(phone.page.getByText('Complete', { exact: true })).toBeVisible() })
  await expect(phone.row('Sweep')).toHaveCount(0)
  await expect(phone.dialog).toHaveCount(0)
  await phone.saved((state) => state.tasks.map((task) => task.content)).toEqual(['Mop'])
  await phone.undo()
  await expect(phone.row('Sweep')).toBeVisible()
  expect((await phone.row('Sweep').boundingBox())!.x).toBeLessThan(30)
})

test('a repeating task comes back in place after swiping', async ({ phone }) => {
  await phone.addTask('Stretch', { due_date: await day(phone, 0), recurrence: 'FREQ=DAILY' })
  await phone.open('/inbox', 'Inbox')
  await phone.swipe(await phone.middle('Stretch'), { x: 170 })
  await expect(phone.row('Stretch')).toContainText('Tomorrow')
  await expect.poll(async () => (await phone.row('Stretch').boundingBox())!.x).toBeLessThan(30)
})

test('swiping to the left picks a date', async ({ phone }) => {
  await withTasks(phone, 'Sweep', 'Mop')
  await phone.swipe(await phone.middle('Mop'), { x: -170 })
  await expect(phone.page.locator('[popover]:popover-open', { has: phone.page.getByLabel('Type a date') })).toBeInViewport({ ratio: 1 })
  // The browser takes a tap right after a swipe as stopping that. People aren't that fast.
  await phone.page.waitForTimeout(400)
  await phone.page.getByRole('button', { name: /^Tomorrow/ }).tap()
  await phone.savedTask('Mop').toMatchObject({ due_date: await day(phone, 1) })
  await expect(phone.row('Mop')).toHaveCount(0)
  // Once, although it's applied while the row goes away.
  await expect(phone.page.getByText('rescheduled')).toHaveCount(1)
})

test('only a clear swipe counts', async ({ phone }) => {
  await withTasks(phone, ...Array.from({ length: 25 }, (_, i) => `Task ${i + 10}`))
  const start = await phone.middle('Task 15')
  await phone.swipe(start, { x: 60 })
  await phone.swipe({ ...start, x: 8 }, { x: 200 })
  await expect(phone.row('Task 15')).toBeVisible()
  // Back to where it started, and off to another task.
  await phone.swipe(start, { x: 170 }, { during: (move) => move(start.x + 20, start.y) })
  await phone.swipe(start, { x: 120, y: 90 })
  // Scrolling still works, also when it isn't straight.
  await phone.swipe(start, { x: 30, y: -200 })
  await expect.poll(() => phone.page.locator('main').evaluate((main) => main.scrollTop)).toBeGreaterThan(100)
  await phone.page.waitForTimeout(500)
  await expect(phone.dialog).toHaveCount(0)
  expect((await phone.state()).tasks).toHaveLength(25)
})

test('holding still drags a task', async ({ phone }) => {
  await phone.addTask('First')
  await phone.addTask('Second')
  await phone.open('/inbox', 'Inbox')
  const names = () => phone.page.locator('main [data-open] .content').allTextContents()
  await expect.poll(names).toEqual(['First', 'Second'])
  await phone.swipe(await phone.middle('First'), { x: 20, y: 60 }, { hold: 400, during: () => phone.page.waitForTimeout(500) })
  await expect.poll(names).toEqual(['Second', 'First'])
})

test('mentions swiping once', async ({ phone }) => {
  await withTasks(phone, 'One', 'Two')
  const hint = phone.page.getByText('You can also swipe a task')
  await phone.page.getByLabel('Complete One').tap()
  await expect(hint).toBeVisible()
  await phone.page.getByRole('button', { name: 'Got it' }).tap()
  await phone.page.getByLabel('Complete Two').tap()
  await expect(phone.row('Two')).toHaveCount(0)
  await expect(hint).toHaveCount(0)
})

test('dialogs are at the bottom, and can be pulled down', async ({ phone }) => {
  const { page } = phone
  await page.getByRole('navigation', { name: 'Shortcuts' }).getByLabel('Add task').tap()
  await page.waitForTimeout(250)
  const box = (await phone.dialog.boundingBox())!
  expect(box).toMatchObject({ x: 0, width: 390 })
  expect(Math.round(box.y + box.height)).toBe(780)
  // Not far enough.
  await phone.swipe({ x: 195, y: box.y + 8 }, { y: 40 }, { during: () => page.waitForTimeout(100) })
  await page.waitForTimeout(300)
  expect(Math.round((await phone.dialog.boundingBox())!.y)).toBe(Math.round(box.y))
  await phone.swipe({ x: 195, y: box.y + 8 }, { y: 190 })
  await expect(phone.dialog).toHaveCount(0)
})

test('a long task scrolls before it can be pulled down', async ({ phone }) => {
  await withTasks(phone, 'Write a book')
  const { id } = (await phone.task('Write a book'))!
  for (let i = 0; i < 20; i++) await phone.addTask(`Chapter ${i}`, { parent_id: id })
  await phone.page.goto(`${phone.url}/today?task=${id}`)
  await expect(phone.dialog.getByText('Chapter 19')).toBeAttached()
  await phone.dialog.evaluate((dialog) => (dialog.scrollTop = 400))
  await phone.swipe({ x: 195, y: 300 }, { y: 200 })
  await expect(phone.dialog).toBeVisible()
  await phone.dialog.evaluate((dialog) => (dialog.scrollTop = 0))
  await phone.page.waitForTimeout(300)
  await phone.swipe({ x: 195, y: 200 }, { y: 350 })
  await expect(phone.dialog).toHaveCount(0)
  await expect(phone.page).toHaveURL(/\/today$/)
})

test('going back closes what is open, one at a time', async ({ phone }) => {
  await withTasks(phone, 'Sweep')
  const { page } = phone
  await page.getByRole('link', { name: 'Upcoming' }).last().tap()
  await expect(page.getByRole('heading', { name: 'Upcoming', level: 1 })).toBeVisible()
  await phone.nameOf('Sweep').tap()
  await phone.dialog.getByLabel('Task actions').tap()
  const menu = page.getByRole('button', { name: 'Copy link' })
  await expect(menu).toBeVisible()
  await page.evaluate(() => history.back())
  await expect(menu).toHaveCount(0)
  await expect(phone.dialog).toBeVisible()
  await page.waitForTimeout(200)
  await page.evaluate(() => history.back())
  await expect(phone.dialog).toHaveCount(0)

  await page.getByRole('button', { name: 'Search' }).last().tap()
  await expect(phone.dialog).toBeVisible()
  await page.evaluate(() => history.back())
  await expect(phone.dialog).toHaveCount(0)
  await page.waitForTimeout(200)
  await page.getByLabel('Open menu').tap()
  await expect(page.locator('aside.open')).toBeVisible()
  await page.evaluate(() => history.back())
  await expect(page.locator('aside.open')).toHaveCount(0)
  await expect(page).toHaveURL(/\/upcoming$/)
  await page.waitForTimeout(200)
  await page.evaluate(() => history.back())
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
})

test('swiping closes the menu', async ({ phone }) => {
  await phone.page.getByLabel('Open menu').tap()
  await phone.page.waitForTimeout(250)
  await phone.swipe({ x: 250, y: 600 }, { x: -180 })
  await expect(phone.page.locator('aside.open')).toHaveCount(0)
})

test('the status bar has the color of the page', async ({ phone }) => {
  const color = () => phone.page.locator('meta[name=theme-color]').getAttribute('content')
  await phone.page.emulateMedia({ colorScheme: 'light' })
  await expect.poll(color).toBe('#ffffff')
  await phone.page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(color).toMatch(/^#[12]/)
})

test('opens from a shortcut, and with what another app shares', async ({ phone, server }) => {
  const manifest = JSON.parse(readFileSync('public/manifest.webmanifest', 'utf8'))
  for (const { src, type } of manifest.icons) {
    const response = await fetch(server.url + src)
    expect(response.headers.get('content-type'), src).toBe(type)
  }
  await phone.page.goto(phone.url + '/search')
  await expect(phone.dialog.getByLabel('Search')).toBeVisible()
  await phone.page.goto(`${phone.url}/add?title=Soup&text=${encodeURIComponent('Soup\nhttps://example.com/soup')}`)
  await expect(phone.dialog.getByLabel('Task name')).toHaveValue('Soup https://example.com/soup')
  await expect(phone.page).toHaveURL(phone.url + '/')
  await phone.dialog.getByRole('button', { name: 'Add', exact: true }).tap()
  await phone.savedTask('Soup https://example.com/soup').toBeTruthy()
})

test('typing is not lost by pulling an open task down', async ({ phone }) => {
  await withTasks(phone, 'Sweep')
  await phone.nameOf('Sweep').tap()
  await phone.dialog.getByLabel('Comment', { exact: true }).tap()
  await phone.page.keyboard.type('Half a comment')
  await phone.swipe({ x: 300, y: 300 }, { y: 300 })
  await phone.page.waitForTimeout(300)
  await expect(phone.dialog.getByLabel('Comment', { exact: true })).toHaveValue('Half a comment')
})

test('fits on a small phone, also held sideways', async ({ phone }) => {
  const { page } = phone
  await page.clock.setFixedTime(new Date('2026-12-30T12:00:00'))
  await page.setViewportSize({ width: 360, height: 700 })
  await phone.open('/today', 'Today')
  // The date stays in one piece.
  const lines = await page.locator('h1 .small').evaluate((date) => { const range = document.createRange(); range.selectNodeContents(date); return range.getClientRects().length })
  expect(lines).toBe(1)

  await phone.addTask('Sweep')
  await phone.open('/inbox', 'Inbox')
  await page.getByLabel('Complete Sweep').tap()
  await phone.saved((state) => state.tasks.length).toBe(0)
  await phone.open('/statistics', 'Statistics')
  await expect(page.locator('.chart .labels')).toBeVisible()
  const labels = await page.locator('.chart .labels span').evaluateAll((all) => all.filter((label) => label.textContent).map((label) => {
    const range = document.createRange()
    range.selectNodeContents(label)
    const { left, right } = range.getBoundingClientRect()
    return { left, right }
  }))
  expect(labels.length).toBeGreaterThan(2)
  labels.slice(1).forEach(({ left }, i) => expect(left).toBeGreaterThan(labels[i].right + 2))

  await page.setViewportSize({ width: 780, height: 360 })
  await phone.addTask('Mop', { due_date: await day(phone, 0) })
  await phone.open('/plan', 'Good afternoon, Anna')
  expect((await page.getByRole('heading', { level: 1 }).boundingBox())!.height).toBeLessThan(45)
})

test('the help says how to swipe, and nothing about what is not there', async ({ phone }) => {
  await phone.page.keyboard.press('?')
  await expect(phone.dialog.getByText('Swipe to the right')).toBeVisible()
  await expect(phone.dialog.getByText('Right-click')).toBeHidden()
})

test('the page behind the menu can’t be reached, and menus stay above the keyboard', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const app = await newPerson(browser, server.url, { viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true })
  await app.signUp()
  await app.page.getByRole('button', { name: 'Open menu' }).tap()
  await expect(app.page.locator('main')).toHaveAttribute('inert')
  await app.page.keyboard.press('Escape')
  await expect(app.page.locator('main')).not.toHaveAttribute('inert')
  await expect(app.page.getByRole('button', { name: 'Open menu' })).toBeFocused()

  await app.page.getByRole('navigation', { name: 'Shortcuts' }).getByRole('button', { name: 'Add task' }).tap()
  await app.dialog.getByRole('button', { name: 'Labels' }).tap()
  const panel = app.page.locator('.panel')
  await expect(panel).toBeVisible()
  await app.page.setViewportSize({ width: 390, height: 440 })
  await expect.poll(async () => { const box = (await panel.boundingBox())!; return box.y >= 0 && box.y + box.height <= 440 }).toBe(true)
  // Only closes that, also when it didn't take over the keyboard.
  await app.page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
  await expect(app.dialog).toHaveCount(1)
  await app.page.context().close()
})

test('messages stay clear of buttons', async ({ phone }) => {
  const { page, dialog } = phone
  for (const name of ['One', 'Two', 'Three']) await phone.addTask(name)
  await phone.open('/inbox', 'Inbox')
  const top = async (of: Locator) => (await of.boundingBox())!.y
  // Above the bar for what is selected.
  await phone.row('One').getByRole('button', { name: /^Complete/ }).click()
  const message = page.locator('.toast').filter({ hasText: 'Task completed' })
  await expect(message).toBeVisible()
  await phone.nameOf('Two').click({ modifiers: ['Control'] })
  const bar = page.getByRole('toolbar')
  await expect(bar).toBeVisible()
  await expect(async () => {
    const box = (await message.boundingBox())!
    expect(box.y + box.height).toBeLessThanOrEqual(await top(bar))
  }).toPass()
  await page.keyboard.press('Escape')
  await expect(bar).toBeHidden()
  // And below those of an open task.
  await phone.nameOf('Three').click()
  const close = dialog.getByRole('button', { name: 'Close', exact: true })
  await expect(close).toBeVisible()
  await expect(async () => {
    const box = (await close.boundingBox())!
    expect(box.y + box.height).toBeLessThanOrEqual(await top(message))
  }).toPass()
})

test('swiping plans the day', async ({ phone }) => {
  const { page } = phone
  const last = await day(phone, -1)
  for (const name of ['Sweep', 'Mop']) await phone.addTask(name, { due_date: last })
  await phone.open('/plan', /Good|Still/)
  const card = page.getByRole('article')
  const swipe = async (x: number) => {
    await expect(card).toHaveCount(1)
    const box = (await card.boundingBox())!
    const name = (await card.textContent())!.includes('Sweep') ? 'Sweep' : 'Mop'
    await phone.swipe({ x: box.x + box.width / 2, y: box.y + box.height / 2 }, { x })
    return name
  }
  // Not far enough.
  await swipe(30)
  await expect(card).toHaveAttribute('aria-label', 'Task 1 of 2')
  await phone.savedTask(await swipe(170)).toMatchObject({ due_date: await day(phone, 0) })
  await expect(page.getByLabel('Task 2 of 2')).toBeVisible()
  await phone.savedTask(await swipe(-170)).toMatchObject({ due_date: await day(phone, 1) })
})
