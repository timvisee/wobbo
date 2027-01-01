// Using Wobbo with a finger, in what browsers do differently from a mouse.
import { day, expect, newPerson, test as base, type App } from './app'

const test = base.extend<{ phone: App }>({
  phone: async ({ browser, server, browserName }, use) => {
    base.skip(browserName === 'firefox', 'does not imitate phones')
    const app = await newPerson(browser, server.url, { viewport: { width: 390, height: 760 }, hasTouch: true, isMobile: true })
    await app.signUp()
    await use(app)
    await app.page.context().close()
  },
})

test('the menu closes for the page that is open already', async ({ phone: { page } }) => {
  await page.getByRole('button', { name: 'Browse' }).tap()
  const menu = page.locator('aside.open')
  await expect(menu).toBeVisible()
  await menu.getByRole('link', { name: /^Today/ }).tap()
  await expect(menu).toHaveCount(0)
})

test('a tap next to a menu only closes that', async ({ phone: app }) => {
  const { page, dialog } = app
  for (const content of ['One', 'Two']) await app.addTask(content, { due_date: await day(app, 0) })
  await app.open('/today', 'Today')
  await page.getByRole('button', { name: 'Add task' }).last().tap()
  await dialog.getByLabel('Task name').fill('Buy milk')
  await dialog.getByRole('button', { name: /^Priority/ }).tap()
  const panel = page.locator('[popover=auto]:popover-open')
  await expect(panel).toBeVisible()
  // What is behind the dialog.
  await page.touchscreen.tap(195, 20)
  await expect(panel).toHaveCount(0)
  await page.waitForTimeout(500)
  await expect(dialog.getByLabel('Task name')).toBeVisible()
  // And then it closes too.
  await page.touchscreen.tap(195, 20)
  await app.closed()
})

test('a chart shows what was tapped', async ({ phone: app }) => {
  const { page } = app
  const { id } = await app.addTask('Done')
  await app.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await app.open('/statistics', 'Statistics')
  const slots = page.locator('.chart .columns').first().locator('.slot')
  await slots.nth(8).tap({ force: true })
  await page.waitForTimeout(200)
  await expect(slots.nth(8)).toHaveClass(/active/)
  await slots.nth(4).tap({ force: true })
  await page.waitForTimeout(200)
  await expect(slots.nth(4)).toHaveClass(/active/)
})

test('a drag that the phone interrupts ends', async ({ phone: app, browserName }) => {
  base.skip(browserName !== 'chromium', 'only there fingers can be imitated')
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  await app.open('/inbox', 'Inbox')
  await expect(app.nameOf('Three')).toBeVisible()
  const { x, y } = (await app.nameOf('One').boundingBox())!
  const client = await page.context().newCDPSession(page)
  const send = (type: 'touchStart' | 'touchMove' | 'touchCancel', dy = 0) => client.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchCancel' ? [] : [{ x: x + 8, y: y + 8 + dy }] })
  await send('touchStart')
  await page.waitForTimeout(400)
  for (let dy = 4; dy < 50; dy += 6) await send('touchMove', dy)
  const dragged = page.locator('#dnd-action-dragged-el')
  await expect(dragged).toBeVisible()
  await send('touchCancel')
  await expect(dragged).toHaveCount(0)
  // And it goes on as usual.
  await app.nameOf('Three').tap()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Three')
})

test('subtasks can be unfolded while selecting', async ({ phone: app }) => {
  const { page } = app
  const { id } = await app.addTask('Parent')
  await app.addTask('Child', { parent_id: id })
  await app.addTask('Other')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Other').tap()
  await app.dialog.getByLabel('Task actions').tap()
  await page.getByRole('button', { name: 'Select', exact: true }).tap()
  const bar = page.getByRole('toolbar', { name: 'Selected tasks' })
  await expect(bar).toContainText('1')
  const fold = page.getByRole('button', { name: /^Subtasks/ })
  const before = await fold.getAttribute('aria-expanded')
  await fold.tap()
  await expect(fold).toHaveAttribute('aria-expanded', before === 'true' ? 'false' : 'true')
  await expect(bar).toContainText('1')
})

test('a tap next to a menu does not start typing either', async ({ phone: app }) => {
  const { page, dialog } = app
  await app.addTask('One', { description: 'Something' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('One').tap()
  await dialog.getByRole('button', { name: /^Priority/ }).tap()
  const panel = page.locator('[popover=auto]:popover-open')
  await expect(panel).toBeVisible()
  const { x, y } = (await dialog.getByLabel('Task name').boundingBox())!
  await page.touchscreen.tap(x + 20, y + 10)
  await expect(panel).toHaveCount(0)
  await page.waitForTimeout(300)
  await expect(dialog.getByLabel('Task name')).not.toBeFocused()
})
