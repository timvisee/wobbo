import type { Browser } from '@playwright/test'
import { type App, day, expect, newPerson, test } from './app'

const PHONE = { viewport: { width: 390, height: 780 }, hasTouch: true }

/** Create a project with a link to it. */
async function share(app: App, can: Record<string, unknown>) {
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Neighbors', ...can })
  return { project: id as string, link: link.id as string, url: `${app.url}/shared/${link.token}` }
}
async function visit(browser: Browser, app: App, url: string, options = {}) {
  const guest = await newPerson(browser, app.url, options)
  await guest.page.goto(url)
  return guest.page
}

test('shares a shopping list without an account', async ({ app, browser }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  await app.addTask('Milk', { project_id: id })
  await app.open(`/project/${id}`, 'Groceries')
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('button', { name: 'New guest link' }).click()
  await page.getByRole('button', { name: /Shopping list/ }).click()
  await page.getByRole('button', { name: 'Create guest link' }).click()
  await expect(page.getByText('See, add, check off tasks')).toBeVisible()
  const link = await page.getByLabel('Guest link', { exact: true }).inputValue()
  await page.keyboard.press('Escape')

  const guest = await visit(browser, app, link, PHONE)
  await expect(guest.getByRole('heading', { name: 'Groceries' })).toBeVisible()
  await guest.getByRole('button', { name: 'Add your name' }).click()
  await guest.getByLabel('Your name').fill('Sam')
  await guest.keyboard.press('Enter')
  await guest.getByLabel('Task name').fill('Bread tomorrow')
  await expect(guest.locator('mark')).toHaveText('tomorrow')
  await guest.getByRole('button', { name: 'Add', exact: true }).click()
  // Both see what the other does right away.
  await expect(app.row('Bread')).toBeVisible()
  await expect.poll(async () => (await app.task('Bread'))?.due_date).toBe(await day(app, 1))
  await app.nameOf('Bread').click()
  await expect(app.dialog.getByText('by Sam (guest)')).toBeVisible()
  await page.keyboard.press('Escape')
  await app.addTask('Eggs', { project_id: id })
  await expect(guest.getByText('Eggs')).toBeVisible()

  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await expect(app.row('Milk')).toHaveCount(0)
  await guest.getByRole('button', { name: 'Undo' }).click()
  await expect(app.row('Milk')).toBeVisible()
  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await guest.getByRole('button', { name: 'Uncheck Milk' }).click()
  await expect(guest.getByRole('button', { name: 'Check off Milk' })).toBeVisible()
  await expect(guest.getByRole('button', { name: /^Change/ })).toHaveCount(0)

  // Remembers who they are.
  await guest.reload()
  await expect(guest.getByText('Adding as Sam')).toBeVisible()
  await guest.context().close()
})

test('changes tasks as a guest', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, change: true })
  await app.api('POST', `/projects/${project}/sections`, { name: 'Bakery' })
  await app.addTask('Bread', { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByRole('button', { name: 'Change Bread' }).click()
  await guest.getByLabel('Name').fill('Rye bread')
  await guest.getByLabel('Date').fill('2027-03-01')
  await guest.getByLabel('Priority').selectOption('Urgent')
  await guest.getByLabel('Section').selectOption('Bakery')
  await guest.getByRole('button', { name: 'Save' }).click()
  await expect(guest.getByRole('heading', { name: 'Bakery' })).toBeVisible()
  await expect.poll(async () => { const task = await app.task('Rye bread'); return [task?.due_date, task?.priority] }).toEqual(['2027-03-01', 1])
  await expect(guest.getByLabel('Task name')).toHaveCount(0)
  await guest.context().close()
})

test('a drop box takes tasks, and shows none', async ({ app, browser }) => {
  const { project, url } = await share(app, { add: true })
  await app.addTask('Secret', { project_id: project })
  const guest = await visit(browser, app, url, PHONE)
  await expect(guest.getByRole('heading', { name: 'Neighbors' })).toBeVisible()
  await guest.getByLabel('Task name').fill('Fix the fence')
  await guest.getByLabel('Note').fill('The left side')
  await guest.getByRole('button', { name: 'Send' }).click()
  await expect(guest.getByText('Sent, thank you!')).toBeVisible()
  await expect.poll(async () => (await app.task('Fix the fence'))?.description).toBe('The left side')
  await expect(guest.getByText('Secret')).toHaveCount(0)
  await guest.context().close()
})

test('asks for a password, and ends when turned off', async ({ app, browser }) => {
  const { link, project, url } = await share(app, { view: true, password: 'tulip' })
  await app.addTask('Milk', { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByLabel('Password').fill('rose')
  await guest.getByRole('button', { name: 'Open' }).click()
  await expect(guest.getByText("That's not the password")).toBeVisible()
  await guest.getByLabel('Password').fill('tulip')
  await guest.getByRole('button', { name: 'Open' }).click()
  await expect(guest.getByText('Milk')).toBeVisible()
  await guest.reload()
  await expect(guest.getByText('Milk')).toBeVisible()

  await app.open(`/project/${project}`, 'Groceries')
  await app.page.getByRole('button', { name: 'Share', exact: true }).click()
  await app.page.getByRole('switch', { name: 'Neighbors works' }).click()
  await expect(guest.getByText('This link doesn’t work anymore')).toBeVisible()
  await app.api('PATCH', `/links/${link}`, { enabled: true })
  await guest.reload()
  await expect(guest.getByText('Milk')).toBeVisible()
  await guest.context().close()
})

test('does not get in the way of the app', async ({ app, browserName }) => {
  test.skip(browserName !== 'chromium', 'service workers')
  // The owner opens their own link, in a browser that has the app stored.
  const { project, url } = await share(app, { view: true })
  await app.addTask('Milk', { project_id: project })
  await app.page.reload()
  await app.page.waitForFunction(() => navigator.serviceWorker.controller)
  await app.page.goto(url)
  await expect(app.page.getByText('Milk')).toBeVisible()
  await expect(app.page.getByText('Shared with Wobbo')).toBeVisible()
  const stored = await app.page.evaluate(async () => {
    const cache = await caches.open('app')
    return { page: await (await cache.match('/'))!.text(), paths: (await cache.keys()).map(({ url }) => url) }
  })
  expect(stored.page).not.toContain('noindex')
  expect(stored.paths.filter((path) => path.includes('shared'))).toEqual([])
  await app.open('/today', 'Today')
})

test('shows the look of the project', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, add: true })
  await app.addTask('Milk', { project_id: project })
  await app.addTask('Bread', { project_id: project })
  await app.api('PUT', `/projects/${project}/look`, { look: { tint: 'green', header: 'kitchen', emoji: '🛒' } })
  const guest = await visit(browser, app, url, PHONE)
  await expect(guest.getByRole('heading', { name: 'Groceries' })).toContainText('🛒')
  await expect(guest.locator('.sheet')).toHaveAttribute('data-tint', 'green')
  await expect(guest.locator('.banner svg')).toBeVisible()
  await guest.screenshot({ path: 'test-results/guest-look.png' })
  await app.api('PUT', `/projects/${project}/look`, { look: null })
  await expect(guest.locator('.banner')).toHaveCount(0)
})

test('the history says what guests did', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, complete: true })
  await app.addTask('Milk', { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByRole('button', { name: 'Add your name' }).click()
  await guest.getByLabel('Your name').fill('Sam')
  await guest.keyboard.press('Enter')
  await expect(guest.getByText('You are Sam')).toBeVisible()
  await guest.getByRole('checkbox', { name: /Milk/ }).or(guest.getByRole('button', { name: /Complete.*Milk|Check off.*Milk/ })).first().click()
  await app.page.goto(`${app.url}/activity`)
  await expect(app.page.getByText('Sam (guest) completed it')).toBeVisible()
  await expect(app.page.getByText('You added it')).toBeVisible()
})

test('can be found in a project that is shared already', async ({ app, browser }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const invite = await app.api('POST', `/projects/${id}/invites`)
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${invite.token}`).catch(() => {})
  await expect.poll(async () => (await app.state()).members[id]?.length).toBe(2)
  await app.open(`/project/${id}`, 'Home')
  await expect(page.getByLabel('People in this project')).toBeVisible()
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await expect(page.getByRole('button', { name: 'New guest link' })).toBeVisible()
  await page.keyboard.press('Escape')
  await page.setViewportSize(PHONE.viewport)
  await page.screenshot({ path: 'test-results/share-phone.png' })
  await page.getByRole('button', { name: 'Project actions' }).click()
  await page.getByRole('button', { name: 'Share and guest links' }).click()
  await expect(page.getByRole('button', { name: 'New guest link' })).toBeVisible()
  // Others learn who can.
  await ben.open(`/project/${id}`, 'Home')
  await ben.page.getByRole('button', { name: 'Share', exact: true }).click()
  await expect(ben.page.getByText('Only Anna can add people and create guest links')).toBeVisible()
  await ben.page.context().close()
})
