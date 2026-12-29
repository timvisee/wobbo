// Links that others open on their own device: guests in a shop, and QR codes.
import { expect, newPerson, test } from './app'

const PHONE = { viewport: { width: 390, height: 780 }, hasTouch: true }

test('a guest can open and use the list without a connection', async ({ app, browser, browserName }) => {
  test.skip(browserName !== 'chromium', 'service workers')
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Shop', view: true, add: true, complete: true })
  await app.addTask('Milk', { project_id: id })
  await app.addTask('Bread', { project_id: id })
  const { page: guest } = await newPerson(browser, app.url, PHONE)
  await guest.goto(`${app.url}/shared/${link.token}`)
  await expect(guest.getByText('Milk')).toBeVisible()
  await guest.waitForFunction(() => navigator.serviceWorker.controller)

  await guest.context().setOffline(true)
  await guest.reload()
  await expect(guest.getByText('No connection')).toBeVisible()
  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await guest.getByLabel('Task name').fill('Eggs')
  await guest.keyboard.press('Enter')
  await expect(guest.getByText('2 changes are waiting')).toBeVisible()
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toBeVisible()
  // The phone may close the page in the meantime.
  await guest.reload()
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toBeVisible()
  await expect(guest.getByText('Eggs')).toBeVisible()
  expect(await app.task('Eggs')).toBeUndefined()

  await guest.context().setOffline(false)
  await expect(guest.getByText('waiting')).toHaveCount(0, { timeout: 15_000 })
  await app.savedTask('Eggs').not.toBeNull()
  await app.savedTask('Milk').toBeNull()

  // Guests don't get the app, and nothing that is kept has the secret link in it.
  const kept = await guest.evaluate(async () => {
    const all = await Promise.all((await caches.keys()).map(async (name) => (await (await caches.open(name)).keys()).map(({ url }) => new URL(url).pathname)))
    return all.flat()
  })
  expect(kept).toContain('/shared/')
  expect(kept.filter((path) => path.includes(link.token) || path === '/')).toEqual([])

  // Nothing stays behind when the link is turned off.
  await app.api('PATCH', `/links/${link.id}`, { enabled: false })
  await expect(guest.getByText('This link doesn’t work anymore')).toBeVisible()
  expect(await guest.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('guest-view')))).toEqual([])
  await guest.context().setOffline(true)
  await guest.reload()
  await expect(guest.getByRole('heading', { name: 'No connection' })).toBeVisible()
  await expect(guest.getByText('Bread')).toHaveCount(0)
  await guest.context().close()
})

test('shows a QR code for links', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  await app.api('POST', `/projects/${id}/links`, { name: 'Shop', view: true, add: true })
  await app.open(`/project/${id}`, 'Groceries')
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('button', { name: 'Guest links' }).click()
  await page.getByRole('button', { name: 'Show a QR code for Groceries' }).click()
  await expect(page.getByRole('img', { name: 'QR code' })).toBeVisible()
  // Goes back to the dialog that it came from.
  await page.keyboard.press('Escape')
  await expect(page.getByRole('img', { name: 'QR code' })).toHaveCount(0)
  await expect(page.getByLabel('Guest link', { exact: true })).toBeVisible()
})

test('says how it works, and does not add things twice', async ({ app, browser }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Shop', view: true, add: true, complete: true })
  await app.addTask('Milk', { project_id: id })
  const { page: guest } = await newPerson(browser, app.url, PHONE)
  await guest.goto(`${app.url}/shared/${link.token}`)
  await expect(guest.getByText('You can add something below and tap a circle to check it off.')).toBeVisible()
  await guest.getByLabel('Task name').fill('milk')
  await guest.keyboard.press('Enter')
  await expect(guest.getByText('“milk” is on the list already')).toBeVisible()
  await expect(guest.getByLabel('Task name')).toHaveValue('')
  await expect(guest.locator('main [data-task]')).toHaveCount(1)
  await guest.getByLabel('Task name').fill('Eggs')
  await guest.keyboard.press('Enter')
  await expect(guest.locator('main [data-task]')).toHaveCount(2)
  await guest.reload()
  await expect(guest.getByText('Eggs')).toBeVisible()
  await expect(guest.getByText('You can add')).toHaveCount(0)
  await guest.context().close()
})

test('adds someone from another project at once', async ({ app, browser }) => {
  const { page } = app
  const home = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const trip = await app.api('POST', '/projects', { name: 'Trip', color: 'blue', layout: 'list' })
  const invite = await app.api('POST', `/projects/${home.id}/invites`)
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${invite.token}`)
  await expect.poll(async () => (await app.state()).members[home.id]?.length).toBe(2)
  await app.open(`/project/${trip.id}`, 'Trip')
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('button', { name: 'Add Ben' }).click()
  await expect(page.getByText('Shared with Ben')).toBeVisible()
  await expect(app.dialog.getByText('ben@example.com')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Add Ben' })).toHaveCount(0)
  await ben.open(`/project/${trip.id}`, 'Trip')
  await ben.page.context().close()
})

test('a guest can go on while the connection is slow', async ({ app, browser }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Shop', view: true, add: true, complete: true })
  await app.addTask('Milk', { project_id: id })
  const { page: guest } = await newPerson(browser, app.url, { ...PHONE, serviceWorkers: 'block' })
  await guest.goto(`${app.url}/shared/${link.token}`)
  await expect(guest.getByText('Milk')).toBeVisible()
  // Without a service worker, as not every browser lets a test hold back what goes through that.
  let answer = () => {}
  const wait = new Promise<void>((done) => (answer = done))
  await guest.context().route('**/api/shared/**', async (route) => { await wait; await route.continue() })
  // Shows what it knows right away, instead of waiting for the server.
  await guest.reload()
  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await guest.getByLabel('Task name').fill('Eggs')
  await guest.keyboard.press('Enter')
  await expect(guest.getByText('Eggs', { exact: true })).toBeVisible()
  await expect(guest.getByText('Saving, 2 changes are waiting')).toBeVisible()
  answer()
  await expect(guest.getByText('Saving')).toHaveCount(0)
  await app.savedTask('Eggs').not.toBeNull()
  await app.savedTask('Milk').toBeNull()
  await guest.context().close()
})
