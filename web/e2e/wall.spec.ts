import { day, expect, newPerson, startServer, test } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

test('shows who does what on a wall', async ({ app, browser }) => {
  const { page } = app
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
  // The icon of the app is there, and loads.
  await expect.poll(() => wall.locator('header img').evaluate((image: HTMLImageElement) => image.naturalWidth)).toBeGreaterThan(0)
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
  for (let i = 0; i < 40; i++) await app.addTask(`Chore ${i}`, { due_date: await day(app, 0) })
  await expect(anna.getByText(/^\d+ more · 1 done$/)).toBeVisible()

  await page.getByRole('button', { name: 'Delete Kitchen' }).click()
  await app.sure('Delete display')
  await expect(wall.getByText('This display was deleted')).toBeVisible()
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

test('has other columns, and shows only some labels', async ({ app, browser }) => {
  const { page } = app
  await app.addTask('Cook dinner', { due_date: await day(app, 0), labels: ['kitchen'], priority: 1 })
  await app.addTask('Mow the lawn', { due_date: await day(app, 0), labels: ['garden'] })
  await app.addTask('Doctor', { due_date: await day(app, 0), labels: ['private'] })
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'New display' }).click()
  await page.getByLabel('Only with one of these labels').check()
  await page.getByRole('button', { name: 'Labels to show: none' }).click()
  await page.getByRole('button', { name: 'kitchen', exact: true }).click()
  await page.getByRole('button', { name: 'garden', exact: true }).click()
  await page.keyboard.press('Escape')
  await page.getByLabel('Columns').selectOption('Label')
  await page.getByRole('button', { name: 'Create display' }).click()
  await expect(page.getByText('@garden @kitchen · by label')).toBeVisible()
  const { page: wall } = await newPerson(browser, app.url, { viewport: { width: 1024, height: 600 } })
  await wall.goto(await page.getByLabel('Display link', { exact: true }).inputValue())
  await expect(wall.locator('.people section')).toHaveText([/garden.*Mow the lawn/s, /kitchen.*Cook dinner/s])
  await expect(wall.getByText('Doctor')).toHaveCount(0)
  await wall.screenshot({ path: 'test-results/wall-label.png' })
  await page.getByRole('button', { name: 'Edit Kitchen' }).click()
  await page.locator('form').filter({ hasText: 'Columns' }).screenshot({ path: 'test-results/wall-form.png' })
  await page.getByLabel('Columns').selectOption('One list')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(wall.locator('.people section')).toHaveText([/Today.*Cook dinner.*Mow the lawn/s])
  await expect(wall.getByText('@garden @kitchen')).toBeVisible()
  await wall.screenshot({ path: 'test-results/wall-list.png' })
  await wall.context().close()
})

test('offers labels that arrive after opening the form', async ({ app }) => {
  const { page } = app
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'New display' }).click()
  await expect(page.getByText('You have no labels yet')).toBeVisible()
  await app.addTask('Cook dinner', { labels: ['kitchen'] })
  await page.getByLabel('Only with one of these labels').check()
  await page.getByRole('button', { name: 'Labels to show: none' }).click()
  await page.getByRole('button', { name: 'kitchen', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Labels to show: kitchen' })).toBeVisible()
})

test('is calm when there is nothing left', async ({ app, browser }) => {
  await app.saved((state) => state.user.settings?.timezone).toBeTruthy()
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'light', clock: '12' })
  const { page: wall } = await newPerson(browser, app.url, { viewport: { width: 800, height: 1280 } })
  await wall.goto(`${app.url}/wall/${token}`)
  await expect(wall.getByRole('heading', { name: 'Nothing to do today' })).toBeVisible()
  // Never on two lines.
  await expect(wall.locator('.clock small')).toHaveText(/AM|PM/i)
  const [clock, date] = [(await wall.locator('.clock').boundingBox())!, (await wall.locator('.date').boundingBox())!]
  expect(clock.x + clock.width).toBeLessThan(date.x)
  expect(clock.height).toBeLessThan(clock.width / 2)
  await app.addTask('Cook dinner', { due_date: await day(app, 0) })
  await expect(wall.locator('.today')).toHaveText(/Cook dinner/)
  await app.api('POST', `/tasks/${(await app.task('Cook dinner'))!.id}/complete`, { today: await day(app, 0) })
  await expect(wall.getByRole('heading', { name: 'All done for today' })).toBeVisible()
  await expect(wall.getByText('1 task is checked off')).toBeVisible()
  await wall.context().close()
})

test('leaves out what is done first when there is little space', async ({ app, browser }) => {
  const today = await day(app, 0)
  for (let i = 0; i < 6; i++) {
    const { id } = await app.addTask(`Done ${i}`, { due_date: today })
    await app.api('POST', `/tasks/${id}/complete`, { today })
  }
  for (let i = 0; i < 5; i++) await app.addTask(`Chore ${i}`, { due_date: today })
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'light', clock: '24' })
  const { page: wall } = await newPerson(browser, app.url, { viewport: { width: 1024, height: 600 } })
  // Another person makes it narrow, with one column there would be room for everything.
  await wall.route('**/api/wall/*/events', (route) => route.abort())
  await wall.route('**/api/wall/*', async (route) => {
    const response = await route.fetch()
    const view = await response.json()
    await route.fulfill({ response, json: { ...view, people: [...view.people, 'Ben', 'Eve'] } })
  })
  await wall.goto(`${app.url}/wall/${token}`)
  for (let i = 0; i < 5; i++) await expect(wall.getByText(`Chore ${i}`)).toBeVisible()
  await expect(wall.getByText('6 done')).toBeVisible()
  await expect(wall.getByText('Done 0')).toBeHidden()
  await wall.context().close()
})

test('counts chores that come back another day, and shows as many tasks as fit', async ({ app, browser }) => {
  await app.saved((state) => state.user.settings?.timezone).toBeTruthy()
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'light', clock: '24' })
  const today = await day(app, 0)
  const { id } = await app.addTask('Sweep', { due_date: today, recurrence: 'FREQ=DAILY' })
  const { page: wall } = await newPerson(browser, app.url, { viewport: { width: 800, height: 600 } })
  await wall.goto(`${app.url}/wall/${token}`)
  await expect(wall.locator('.today')).toHaveText(/Sweep/)
  await app.api('POST', `/tasks/${id}/complete`, { today })
  await expect(wall.getByRole('heading', { name: 'All done for today' })).toBeVisible()
  for (let i = 1; i <= 60; i++) await app.addTask(`Chore ${i}`, { due_date: today })
  const list = wall.locator('ul').first()
  await expect(wall.locator('[data-more]').first()).toHaveText(/^\d+ more/)
  const state = () => list.evaluate((list) => ({
    over: list.scrollHeight - list.clientHeight, shown: [...list.querySelectorAll<HTMLElement>('[data-item]')].filter((item) => !item.hidden).length,
    more: parseInt(list.querySelector('[data-more]')!.textContent!),
  }))
  await expect.poll(async () => { const { shown, more } = await state(); return shown + more }).toBe(60)
  const { over, shown } = await state()
  expect(over).toBeLessThanOrEqual(1)
  expect(shown).toBeGreaterThan(5)
  await wall.context().close()
})

test('gets a new version by itself, once the server has it', async ({ app, browser }) => {
  await app.addTask('Cook dinner', { due_date: await day(app, 0) })
  const { token } = await app.api('POST', '/me/walls', { name: 'Kitchen', theme: 'dark', clock: '24' })
  const { page: wall } = await newPerson(browser, app.url)
  await wall.goto(`${app.url}/wall/${token}`)
  await expect(wall.getByText('Cook dinner')).toBeVisible()
  await wall.evaluate(() => Object.assign(window, { before: true }))
  // The server was upgraded, but its pages aren't there yet.
  let restarting = true
  await wall.route(`**/api/wall/${token}/events`, (route) => route.abort())
  await wall.route(`**/api/wall/${token}`, async (route) => {
    const response = await route.fetch()
    await route.fulfill({ response, json: { ...(await response.json()), version: 'new' } })
  })
  const asked: string[] = []
  await wall.route(`${app.url}/wall/${token}`, (route) => {
    asked.push(route.request().resourceType())
    return restarting ? route.fulfill({ status: 502, body: 'Bad gateway' }) : route.continue()
  })
  await wall.evaluate(() => dispatchEvent(new Event('online')))
  await expect.poll(() => asked.length).toBeGreaterThan(0)
  await expect(wall.getByText('Cook dinner')).toBeVisible()
  expect(await wall.evaluate(() => 'before' in window)).toBe(true)
  restarting = false
  await wall.evaluate(() => dispatchEvent(new Event('online')))
  await wall.waitForFunction(() => !('before' in window))
  await expect(wall.getByText('Cook dinner')).toBeVisible()
  await wall.context().close()
})

test('keeps the time of where it hangs', async ({ app, browser }) => {
  const { page } = app
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'New display' }).click()
  await page.getByLabel('Clock').selectOption('24 hours')
  await page.getByLabel('Time zone of the screen').selectOption('Asia/Tokyo')
  await page.getByRole('button', { name: 'Create display' }).click()
  const { page: wall } = await newPerson(browser, app.url)
  await wall.goto(await page.getByLabel('Display link', { exact: true }).inputValue())
  const tokyo = () => new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: 'Asia/Tokyo' }).format()
  await expect.poll(async () => (await wall.locator('.clock').textContent()) === tokyo()).toBe(true)
  // Also after changing something else.
  await page.getByRole('button', { name: 'Edit Kitchen' }).click()
  await expect(page.getByLabel('Time zone of the screen')).toHaveValue('Asia/Tokyo')
  await wall.context().close()
})
