import { type App, expect, test } from './app'

// It would ask the server itself, where Firefox doesn't let a test in between.
test.use({ serviceWorkers: 'block' })

/** As if the server was upgraded. */
const upgrade = ({ page }: App) => page.context().route('**/index.html', async (route) => {
  const response = await route.fetch()
  await route.fulfill({ response, body: (await response.text()).replace(/(<script type="module"[^>]* src="\/assets\/)/, '$1new-') })
})
const away = (app: App, on: boolean) => app.page.evaluate((hidden) => {
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })
  document.dispatchEvent(new Event('visibilitychange'))
}, on)

test('says that there is a new version while it is used', async ({ app }) => {
  const { page } = app
  await page.clock.install()
  await app.open('/today', 'Today')
  const note = page.getByText('There is a new version of Wobbo')
  await page.clock.runFor(16 * 60_000)
  await expect(note).toHaveCount(0)
  await upgrade(app)
  // Just after the next check, as that has a time limit which this clock counts for too.
  await page.clock.runFor(14 * 60_000 + 3000)
  await expect(note).toBeVisible()
  await page.evaluate(() => Object.assign(window, { before: true }))
  await page.getByRole('button', { name: 'Refresh' }).click()
  await page.waitForFunction(() => !('before' in window))
})

test('refreshes by itself after nobody was there for a while', async ({ app }) => {
  const { page } = app
  await page.clock.install()
  await app.open('/today', 'Today')
  await page.evaluate(() => Object.assign(window, { before: true }))
  await upgrade(app)
  // Not when it was only for a moment.
  await away(app, true)
  await page.clock.runFor(5 * 60_000)
  await away(app, false)
  await page.waitForTimeout(500)
  expect(await page.evaluate(() => 'before' in window)).toBe(true)
  await away(app, true)
  await page.clock.fastForward(40 * 60_000)
  await away(app, false)
  await page.waitForFunction(() => !('before' in window))
})

test('a key can expire soon', async ({ app }) => {
  const { page } = app
  await app.open('/settings/api', 'Settings')
  await page.getByRole('button', { name: 'New key' }).click()
  await page.getByLabel('Name', { exact: true }).fill('Sync for now')
  await page.getByLabel('Expires').selectOption('In 30 minutes')
  await page.getByRole('button', { name: 'Create key' }).click()
  await expect(page.getByLabel('API key', { exact: true })).toBeVisible()
  const [key] = await app.api('GET', '/me/keys')
  expect(Math.abs(key.expires_at - Date.now() - 30 * 60_000)).toBeLessThan(60_000)
  // With the time, as only the day says little.
  await expect(page.getByText(/^Expires .*\d:\d\d/)).toBeVisible()
})
