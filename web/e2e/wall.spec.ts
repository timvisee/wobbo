import { day, expect, newPerson, startServer, test } from './app'

test('shows who does what on a wall', async ({ app, browser }) => {
  const { page } = app
  page.on('dialog', (dialog) => dialog.accept())
  await app.saved((state) => state.user.settings?.timezone).toBeTruthy()
  await app.addTask('Cook dinner', { due_date: await day(app, 0), due_time: '18:00' })
  await app.addTask('Taxes', { due_date: await day(app, -1) })
  await app.addTask('Dentist', { due_date: await day(app, 1) })
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'New display' }).click()
  await page.getByLabel('Clock').selectOption('24 hours')
  await page.getByRole('button', { name: 'Create display' }).click()
  const link = await page.getByLabel('Display link', { exact: true }).inputValue()

  const { page: wall } = await newPerson(browser, app.url, { viewport: { width: 1024, height: 600 } })
  await wall.goto(link)
  await expect(wall.locator('.clock')).toHaveText(/^\d\d:\d\d$/)
  const anna = wall.locator('.people section').filter({ hasText: 'Anna' })
  await expect(anna.getByText('Cook dinner')).toBeVisible()
  await expect(anna.getByText('yesterday')).toBeVisible()
  await expect(wall.locator('footer').getByText('Dentist')).toBeVisible()
  // Follows along.
  await app.addTask('Bake a cake', { due_date: await day(app, 0) })
  await expect(anna.getByText('Bake a cake')).toBeVisible()
  const task = (await app.task('Taxes'))!
  await app.api('POST', `/tasks/${task.id}/complete`, { today: await day(app, 0) })
  await expect(anna.locator('.done')).toHaveText(/Taxes/)
  // Says how much doesn't fit.
  for (let i = 0; i < 12; i++) await app.addTask(`Chore ${i}`, { due_date: await day(app, 0) })
  await expect(anna.getByText(/^\d+ more$/)).toBeVisible()

  await page.getByRole('button', { name: 'Remove Kitchen' }).click()
  await expect(wall.getByText('This display was removed')).toBeVisible()
  await wall.context().close()
})

test('comes back by itself after the server was gone', async ({ browser }) => {
  const server = await startServer()
  const app = await newPerson(browser, server.url)
  await app.signUp()
  await app.addTask('Cook dinner', { due_date: await day(app, 0) })
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'dark', clock: '24' })
  const { page: wall } = await newPerson(browser, server.url)
  let down = false
  await wall.route('**/api/wall/**', (route) => (down ? route.abort() : route.continue()))
  await wall.goto(`${server.url}/wall/${token}`)
  await expect(wall.getByText('Cook dinner')).toBeVisible()
  down = true
  await wall.evaluate(() => dispatchEvent(new Event('online')))
  await expect(wall.getByText('No connection')).toBeVisible()
  await expect(wall.getByText('Cook dinner')).toBeVisible()
  down = false
  await expect(wall.getByText('No connection')).toHaveCount(0, { timeout: 12_000 })
  await wall.context().close()
  await app.page.context().close()
  await server.stop()
})

test('moves on at midnight', async ({ app, browser }) => {
  await app.saved((state) => state.user.settings?.timezone).toBeTruthy()
  await app.addTask('Dentist', { due_date: await day(app, 1) })
  await app.addTask('Cook dinner', { due_date: await day(app, 0) })
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'auto', clock: '24' })
  // Somewhere else in the world, which should not matter.
  const { page: wall } = await newPerson(browser, app.url, { timezoneId: 'Asia/Tokyo' })
  const almost = await app.page.evaluate(() => new Date(new Date().setHours(23, 59, 50, 0)).getTime())
  await wall.clock.install({ time: almost })
  await wall.goto(`${app.url}/wall/${token}`)
  await expect(wall.locator('.clock')).toHaveText('23:59')
  await expect(wall.locator('.today')).toHaveText(/Cook dinner/)
  await expect(wall.locator('html')).toHaveAttribute('data-theme', 'dark')
  await wall.clock.fastForward(15_000)
  await expect(wall.locator('.clock')).toHaveText('00:00')
  await expect(wall.locator('.today')).toHaveText(/Dentist/)
  await expect(wall.locator('.overdue')).toHaveText(/Cook dinner/)
})
