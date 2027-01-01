// What happens in daily life: a page that stays open, several tabs, and browsers that keep nothing.
import { App, day, expect, newPerson, test } from './app'

test('goes on to the next day while a page stays open', async ({ app, browser }) => {
  await app.addTask('For today', { due_date: await day(app, 0) })
  await app.addTask('For tomorrow', { due_date: await day(app, 1) })
  const other = await newPerson(browser, app.url)
  const { page } = other
  // In the time zone of the browser, which can be another one than that of the tests.
  const late = await app.page.evaluate(() => new Date().setHours(23, 59, 20, 0))
  await page.clock.install({ time: late })
  await page.goto(app.url)
  await other.signIn()
  await expect(other.row('For today')).toBeVisible()
  await expect(other.row('For tomorrow')).toHaveCount(0)
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.keyboard.type('Half typed')
  await page.clock.runFor(60_000)
  await expect(other.row('For tomorrow')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Overdue' })).toBeVisible()
  await expect(page.getByLabel('Task name')).toHaveValue('Half typed')
  await page.keyboard.press('Enter')
  await app.savedTask('Half typed').toMatchObject({ due_date: await day(app, 1) })
  await page.context().close()
})

test('two tabs that both go on offline lose nothing', async ({ app }) => {
  const { page } = app
  await app.addTask('Shared')
  await app.open('/inbox', 'Inbox')
  const second = new App(await page.context().newPage(), app.url)
  await second.open('/inbox', 'Inbox')
  for (const tab of [app, second]) await expect(tab.row('Shared')).toBeVisible()
  await page.context().setOffline(true)
  await app.quickAdd('From the first')
  await second.quickAdd('From the second')
  await second.row('Shared').getByRole('button', { name: 'Complete Shared' }).click()
  await expect(second.row('Shared')).toHaveCount(0)
  await app.quickAdd('Also from the first')
  // One is closed before there is a connection again.
  await second.page.waitForTimeout(500)
  await second.page.close()
  await page.context().setOffline(false)
  await expect.poll(async () => (await app.state()).tasks.filter(({ completed_at }) => !completed_at).map(({ content }) => content).sort(), { timeout: 20_000 })
    .toEqual(['Also from the first', 'From the first', 'From the second'])
  await expect(app.row('From the second')).toBeVisible()
})

for (const broken of ['missing', 'refusing', 'full']) {
  test(`works in a browser with ${broken} storage`, async ({ app, browser }) => {
    const other = await newPerson(browser, app.url)
    const { page } = other
    const errors: string[] = []
    page.on('pageerror', ({ message }) => errors.push(message))
    await page.addInitScript((broken) => {
      const fail = () => { throw new DOMException('The quota has been exceeded.', 'QuotaExceededError') }
      if (broken === 'missing') Object.defineProperty(window, 'indexedDB', { value: undefined })
      if (broken === 'refusing') {
        IDBFactory.prototype.open = () => { throw new DOMException('Not allowed', 'SecurityError') }
      }
      if (broken !== 'missing') {
        IDBObjectStore.prototype.put = fail
        IDBObjectStore.prototype.add = fail
        Storage.prototype.setItem = fail
      }
    }, broken)
    await page.goto(app.url)
    await other.signIn()
    await other.quickAdd('Still works')
    await app.savedTask('Still works').not.toBeNull()
    await page.getByRole('link', { name: 'Inbox' }).first().click()
    await expect(other.row('Still works')).toBeVisible()
    await other.row('Still works').getByRole('button', { name: 'Complete Still works' }).click()
    await expect.poll(async () => (await app.state()).tasks.filter(({ completed_at }) => !completed_at).length).toBe(0)
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Inbox', level: 1 })).toBeVisible()
    expect(errors).toEqual([])
    await page.context().close()
  })
}
