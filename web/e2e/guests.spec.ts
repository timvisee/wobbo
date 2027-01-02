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
  await page.getByRole('button', { name: 'Guest links' }).click()
  await page.getByRole('button', { name: 'New guest link' }).click()
  // Deleting what is checked off requires seeing that.
  const [seen, clear] = [page.getByLabel('See checked off tasks'), page.getByLabel('Delete checked off tasks')]
  await clear.check()
  await seen.uncheck()
  await expect(clear).not.toBeChecked()
  await page.getByRole('button', { name: /Shopping list/ }).click()
  await expect(seen).toBeChecked()
  await page.getByRole('button', { name: 'Create guest link' }).click()
  await expect(page.getByText('See, add, and check off tasks')).toBeVisible()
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
  await expect(guest.getByText('“Milk” is back on the list')).toBeVisible()
  await guest.getByRole('button', { name: 'Undo' }).last().click()
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toBeVisible()
  await expect(app.row('Milk')).toHaveCount(0)
  await guest.getByRole('button', { name: 'Uncheck Milk' }).click()
  await expect(app.row('Milk')).toBeVisible()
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

test('keeps what a guest types when the link changes', async ({ app, browser }) => {
  const { link, project, url } = await share(app, { view: true, change: true })
  const long = `Bread ${'with seeds '.repeat(60)}`.trim()
  await app.addTask(long, { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByRole('button', { name: 'Change Bread' }).click()
  await guest.getByLabel('Note').fill('From the market')
  const path = `/links/${link}`
  await app.api('PATCH', path, { password: 'tulip' })
  await guest.getByLabel('Password').fill('tulip')
  await guest.getByRole('button', { name: 'Open' }).click()
  await expect(guest.getByLabel('Note')).toHaveValue('From the market')
  await guest.getByLabel('Name').fill(`${long} too`)
  await guest.getByRole('button', { name: 'Save' }).click()
  await expect.poll(async () => (await app.task(`${long} too`))?.description).toBe('From the market')
  await guest.getByRole('button', { name: 'Change Bread' }).click()
  await guest.getByLabel('Note').fill('From the baker')
  await app.api('PATCH', path, { change: false })
  await expect(guest.getByText('Changing tasks was turned off')).toBeVisible()
  await expect(guest.getByRole('button', { name: 'Copy' })).toBeVisible()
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
  await expect(guest.getByText("That’s not the password")).toBeVisible()
  await guest.getByLabel('Password').fill('tulip')
  await guest.getByRole('button', { name: 'Open' }).click()
  await expect(guest.getByText('Milk')).toBeVisible()
  await guest.reload()
  await expect(guest.getByText('Milk')).toBeVisible()

  await app.open(`/project/${project}`, 'Groceries')
  await app.page.getByRole('button', { name: 'Share', exact: true }).click()
  await app.page.getByRole('button', { name: 'Guest links' }).click()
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
  const about = app.page.getByRole('link', { name: 'Wobbo' })
  await expect(about).toHaveAttribute('href', 'https://wobbo.app/')
  // The address of this page is a secret.
  await expect(about).toHaveAttribute('rel', /noreferrer/)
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
  await page.getByRole('button', { name: 'Guest links' }).click()
  await expect(page.getByRole('button', { name: 'New guest link' })).toBeVisible()
  await page.keyboard.press('Escape')
  await page.setViewportSize(PHONE.viewport)
  await page.screenshot({ path: 'test-results/share-phone.png' })
  await page.getByRole('button', { name: 'Project actions' }).click()
  await page.getByRole('button', { name: 'Share and guest links' }).click()
  await page.getByRole('button', { name: 'Guest links', exact: true }).click()
  await expect(page.getByRole('button', { name: 'New guest link' })).toBeVisible()
  // Others learn who can.
  await ben.open(`/project/${id}`, 'Home')
  await ben.page.getByRole('button', { name: 'Share', exact: true }).click()
  await expect(ben.page.getByText('Only Anna can add people and create guest links')).toBeVisible()
  await ben.page.context().close()
})

test('fills a large screen, with a header from edge to edge', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, add: true, complete: true })
  await app.api('PUT', `/projects/${project}/look`, { look: { tint: 'teal', header: 'kitchen', emoji: '🛒' } })
  const { id: section_id } = await app.api('POST', `/projects/${project}/sections`, { name: 'Bakery' })
  await app.addTask('Milk', { project_id: project })
  await app.addTask('Bread', { project_id: project, section_id })
  const guest = await visit(browser, app, url, { viewport: { width: 1440, height: 900 } })
  const box = async (query: string) => (await guest.locator(query).boundingBox())!
  await expect(guest.locator('.banner svg')).toBeVisible()
  const fits = async () => {
    const [sheet, banner] = [await box('.sheet'), await box('.banner')]
    // Apart from the border.
    expect(Math.abs(sheet.width - banner.width)).toBeLessThanOrEqual(2)
    return sheet.width
  }
  expect(await fits()).toBeLessThan(700)
  await guest.getByRole('button', { name: 'Fill the screen' }).click()
  expect(await fits()).toBe(1440)
  const [milk, bread] = [await box('[data-task]:has-text("Milk")'), await box('[data-task]:has-text("Bread")')]
  expect(bread.x).toBeGreaterThan(milk.x + milk.width)
  await guest.reload()
  await expect(guest.getByRole('button', { name: 'Fill the screen' })).toHaveAttribute('aria-pressed', 'true')

  // Says what happened, without covering where to type.
  await guest.getByLabel('Task name').fill('Rolls /bakery')
  await guest.keyboard.press('Enter')
  const message = guest.getByText('Added “Rolls” to Bakery')
  await expect(message).toBeVisible()
  await expect(guest.locator('[data-task]', { hasText: 'Rolls' })).toHaveClass(/fresh/)
  expect((await message.boundingBox())!.y + 30).toBeLessThan((await box('form.add')).y)
  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await expect(guest.getByText('Checked off “Milk”')).toBeVisible()
  await expect.poll(async () => (await app.state()).tasks.some((task) => task.content === 'Milk' && !task.completed_at)).toBe(false)
  await guest.context().close()
})

test('opens a task to see more, and only the circle checks it off', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, complete: true })
  const milk = await app.addTask('Milk', { project_id: project, description: 'The one with the green cap', priority: 2, labels: ['dairy'], due_date: await day(app, 1) })
  await app.addTask('Check the date', { parent_id: milk.id })
  const guest = await visit(browser, app, url)
  await guest.getByText('Milk', { exact: true }).click()
  const dialog = guest.getByRole('dialog')
  await expect(dialog.getByRole('heading', { name: 'Milk' })).toBeVisible()
  for (const text of ['The one with the green cap', 'Tomorrow', 'High', '@dairy', 'Check the date']) await expect(dialog.getByText(text)).toBeVisible()
  await guest.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  expect(await app.task('Milk')).toMatchObject({ completed_at: null })
  await guest.getByText('Milk', { exact: true }).click()
  await dialog.getByRole('button', { name: 'Check off', exact: true }).click()
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toBeVisible()
  await guest.context().close()
})

test('deletes what is checked off, if allowed', async ({ app, browser }) => {
  const { project, link, url } = await share(app, { view: true, complete: true })
  for (const name of ['Milk', 'Bread', 'Eggs']) await app.addTask(name, { project_id: project })
  const guest = await visit(browser, app, url)
  for (const name of ['Milk', 'Bread', 'Eggs']) await guest.getByRole('button', { name: `Check off ${name}` }).click()
  await expect(guest.getByRole('button', { name: /^Uncheck/ })).toHaveCount(3)
  await expect(guest.getByRole('button', { name: /^Delete/ })).toHaveCount(0)
  await app.api('PATCH', `/links/${link}`, { done: false })
  await expect(guest.getByRole('button', { name: /^Uncheck/ })).toHaveCount(0)
  await app.api('PATCH', `/links/${link}`, { done: true, clear: true })
  await guest.getByRole('button', { name: 'Delete Milk' }).click()
  await guest.getByRole('button', { name: 'Delete task', exact: true }).click()
  await expect(guest.getByRole('button', { name: /^Uncheck/ })).toHaveCount(2)
  await guest.getByRole('button', { name: 'Delete all' }).click()
  await guest.getByRole('button', { name: 'Delete tasks', exact: true }).click()
  await expect(guest.getByRole('button', { name: /^Uncheck/ })).toHaveCount(0)
  await expect.poll(async () => (await app.api('GET', '/trash')).length).toBe(3)
  await guest.context().close()
})

test('does not move a task that is being clicked', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, complete: true })
  for (const name of ['Milk', 'Bread', 'Eggs']) await app.addTask(name, { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByRole('button', { name: 'Check off Bread' }).hover()
  await guest.mouse.down()
  await guest.getByRole('button', { name: 'Check off Milk' }).dispatchEvent('click')
  await guest.waitForTimeout(900)
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toHaveCount(0)
  await guest.mouse.up()
  await expect(guest.getByRole('button', { name: /^Uncheck/ })).toHaveCount(2)
  await guest.context().close()
})

test('uses the account of who is signed in', async ({ app }) => {
  const { page } = app
  const { url } = await share(app, { view: true, add: true, complete: true })
  await page.goto(url)
  await expect(page.getByText('Adding as Anna, with your account')).toBeVisible()
  const add = async (name: string) => {
    await page.getByLabel('Task name').fill(name)
    await page.keyboard.press('Enter')
    await expect.poll(async () => !!(await app.task(name))).toBe(true)
    return (await app.task(name))!
  }
  const me = (await app.state()).user.id
  expect(await add('Milk')).toMatchObject({ created_by: me, guest_name: null })
  await page.getByText('with your account').click()
  await page.getByLabel('Your name').fill('Someone')
  await page.keyboard.press('Enter')
  await expect(page.getByText('Adding as Someone')).toBeVisible()
  expect(await add('Bread')).toMatchObject({ created_by: null, guest_name: 'Someone' })
  await page.reload()
  await page.getByText('Adding as Someone').click()
  await page.getByRole('button', { name: 'Use my account' }).click()
  await expect(page.getByText('Adding as Anna')).toBeVisible()
})

test('the mascot is in the middle when nothing is left', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, complete: true, add: true })
  await app.addTask('Milk', { project_id: project })
  const guest = await visit(browser, app, url)
  const centered = async (text: string) => {
    await expect(guest.getByText(text)).toBeVisible()
    const box = (await guest.locator('.mascot').boundingBox())!
    expect(Math.abs(box.x + box.width / 2 - guest.viewportSize()!.width / 2)).toBeLessThan(8)
  }
  await guest.getByRole('button', { name: /Milk/ }).first().click()
  await centered('Nothing on the list')
  await guest.goto(`${app.url}/shared/nothing-here`)
  await centered('This link doesn’t work anymore')
})

test('asks a guest before leaving changes behind, and keeps them when someone completes the task', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, change: true, done: true })
  const { id } = await app.addTask('Milk', { project_id: project })
  const guest = await visit(browser, app, url)
  await guest.getByRole('button', { name: 'Change Milk' }).click()
  const dialog = guest.getByRole('dialog', { name: 'Change task' })
  // Nothing changed, so there is nothing to ask.
  await guest.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await guest.getByRole('button', { name: 'Change Milk' }).click()
  await dialog.getByLabel('Name').fill('Oat milk')
  await guest.keyboard.press('Escape')
  await guest.getByRole('dialog', { name: 'Leave without saving?' }).getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog.getByLabel('Name')).toHaveValue('Oat milk')
  await app.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await guest.waitForTimeout(1500)
  await expect(dialog.getByLabel('Name')).toHaveValue('Oat milk')
  await guest.keyboard.press('Escape')
  await guest.getByRole('button', { name: 'Leave', exact: true }).click()
  await expect(dialog).toHaveCount(0)
})

test('what could not be sent can be copied, whether the link ended or not', async ({ app, browser }) => {
  const { link, url } = await share(app, { view: true, add: true })
  // Safari's engine doesn't let tests hold back requests that go past a service worker.
  const guest = await visit(browser, app, url, { serviceWorkers: 'block' })
  const add = async (...names: string[]) => {
    for (const name of names) {
      await guest.getByLabel('Task name').fill(name)
      await guest.getByRole('button', { name: 'Add', exact: true }).click()
    }
  }
  await expect(guest.getByLabel('Task name')).toBeVisible()
  // No connection for a while, in which adding isn't allowed anymore.
  await guest.route('**/api/shared/**', (route) => route.abort())
  await add('One', 'Two', 'Three', 'Four', 'Five')
  await expect(guest.getByText('5 changes are waiting')).toBeVisible()
  await app.api('PATCH', `/links/${link}`, { add: false })
  await guest.unroute('**/api/shared/**')
  const lost = guest.locator('.toast', { hasText: 'Couldn’t save 5 changes' })
  await expect(lost.getByRole('button', { name: 'Copy' })).toBeVisible({ timeout: 15_000 })

  await app.api('PATCH', `/links/${link}`, { add: true })
  await guest.reload()
  await expect(guest.getByLabel('Task name')).toBeVisible()
  await guest.route('**/api/shared/**', (route) => route.abort())
  await add('Six', 'Seven')
  await app.api('PATCH', `/links/${link}`, { enabled: false })
  await guest.unroute('**/api/shared/**')
  await expect(guest.getByText('This link doesn’t work anymore')).toBeVisible({ timeout: 15_000 })
  await expect(guest.getByRole('listitem').filter({ hasText: /^(Six|Seven)$/ })).toHaveCount(2)
  await guest.context().close()
})

test('a list that a guest pastes becomes separate tasks', async ({ app, browser }) => {
  const { project, url } = await share(app, { view: true, add: true })
  const guest = await visit(browser, app, url)
  await guest.getByLabel('Task name').fill('- Milk\n- [ ] Eggs\n3. Bread')
  await guest.getByRole('button', { name: 'Add', exact: true }).click()
  await app.saved((state) => state.tasks.filter(({ project_id }) => project_id === project).map(({ content }) => content).sort()).toEqual(['Bread', 'Eggs', 'Milk'])
  await guest.context().close()
})
