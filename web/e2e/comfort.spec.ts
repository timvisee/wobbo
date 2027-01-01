// Small things that save a step, or say what happened.
import { day, expect, newPerson, test, type App } from './app'

const project = async (app: App) => (await app.api('POST', '/projects', { name: 'Work', color: 'blue', layout: 'list' })).id as string
const toast = (app: App, text: string) => app.page.locator('.toast', { hasText: text })

test('another page starts at its top', async ({ app }) => {
  const { page } = app
  const work = await project(app)
  for (let i = 0; i < 40; i++) {
    await app.addTask(`Here ${i}`)
    await app.addTask(`There ${i}`, { project_id: work })
  }
  await app.open('/inbox', 'Inbox')
  await expect(app.nameOf('Here 39')).toBeAttached()
  const main = page.locator('main')
  await main.evaluate((main) => main.scrollTo(0, 800))
  await page.locator('aside').getByRole('link', { name: 'Work' }).click()
  await expect(app.nameOf('There 39')).toBeAttached()
  expect(await main.evaluate((main) => main.scrollTop)).toBe(0)
  // And goes on where it was when going back.
  await page.goBack()
  await expect(app.nameOf('Here 39')).toBeAttached()
  await expect.poll(() => main.evaluate((main) => main.scrollTop)).toBe(800)
})

test('goes from an open task to its project and back, and finds it by date', async ({ app }) => {
  const { page, dialog } = app
  const work = await project(app)
  await app.addTask('Dentist', { project_id: work, due_date: await day(app, 1) })
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('/')
  await page.keyboard.type('dentist')
  await expect(dialog.getByText('Tomorrow · Work')).toBeVisible()
  await page.keyboard.press('Enter')
  await expect(dialog.getByLabel('Task name')).toHaveValue('Dentist')
  await dialog.getByLabel('Task actions').click()
  await dialog.getByRole('button', { name: 'Go to project' }).click()
  await expect(page).toHaveURL(new RegExp(`/project/${work}$`))
  await expect(dialog).toHaveCount(0)
  await app.nameOf('Dentist').click()
  await dialog.getByLabel('Task actions').click()
  await expect(dialog.getByRole('button', { name: 'Duplicate' })).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Go to project' })).toHaveCount(0)
})

test('a date that is removed from an open task comes back with a key', async ({ app }) => {
  const { page, dialog } = app
  const date = await day(app, 1)
  await app.addTask('Plants', { due_date: date, due_time: '10:00', recurrence: 'FREQ=WEEKLY' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Plants').click()
  const button = dialog.getByRole('button', { name: /^Date/ })
  // Only looking says nothing.
  await button.click()
  await page.keyboard.press('Escape')
  await expect(toast(app, 'rescheduled')).toHaveCount(0)
  await button.click()
  await dialog.getByRole('button', { name: /^(No|Remove) date/ }).click()
  await app.savedTask('Plants').toMatchObject({ due_date: null, recurrence: null })
  await expect(toast(app, 'Task rescheduled')).toBeVisible()
  await page.keyboard.press('z')
  await app.savedTask('Plants').toMatchObject({ due_date: date, due_time: '10:00', recurrence: 'FREQ=WEEKLY' })
  await expect(dialog).toHaveCount(1)
})

test('says why a task goes back in a sorted project', async ({ app }) => {
  const work = await project(app)
  await app.api('PATCH', `/projects/${work}`, { view: { sort: 'name' } })
  for (const content of ['Apples', 'Bread', 'Cheese']) await app.addTask(content, { project_id: work })
  await app.open(`/project/${work}`, 'Work')
  await app.drag(app.nameOf('Cheese'), app.nameOf('Apples'), { x: 10, y: 2 })
  await toast(app, 'fixed order: name').getByRole('button', { name: 'Sort by hand' }).click()
  await app.saved((state) => state.projects.find(({ id }) => id === work)!.view?.sort ?? 'manual').toBe('manual')
})

test('several tasks can be assigned on a phone', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const app = await newPerson(browser, server.url, { viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true })
  const { page } = app
  await app.signUp()
  const work = await project(app)
  const { token } = await app.api('POST', `/projects/${work}/invites`)
  await (await newPerson(browser, server.url)).signUp('Sam', 'sam@example.com', `/invite/${token}`)
  for (const width of [360, 320]) {
    await page.setViewportSize({ width, height: 740 })
    for (const content of ['One', 'Two']) await app.addTask(`${content} ${width}`, { project_id: work })
    await app.open(`/project/${work}`, 'Work')
    await app.nameOf(`One ${width}`).tap()
    await app.dialog.getByLabel('Task actions').tap()
    await app.dialog.getByRole('button', { name: 'Select', exact: true }).tap()
    const bar = page.getByRole('toolbar', { name: 'Selected tasks' })
    await expect(bar).toContainText('1')
    await app.nameOf(`Two ${width}`).tap()
    await expect(bar).toContainText('2')
    // All of it fits, and is large enough for a finger.
    const sizes = await bar.evaluate((bar) => [...bar.querySelectorAll('button')].map((button) => button.getBoundingClientRect()).filter(({ width }) => width).map(({ left, right, width }) => ({ left, right, width })))
    expect(Math.min(...sizes.map(({ width }) => width))).toBeGreaterThanOrEqual(33)
    expect(Math.max(...sizes.map(({ right }) => right))).toBeLessThanOrEqual(width)
    await page.screenshot({ path: `${test.info().outputDir}/bar-${width}.png` })
    await bar.getByLabel('More actions').tap()
    await bar.getByRole('button', { name: /^Assign/ }).tap()
    await bar.getByRole('button', { name: 'Sam' }).tap()
    await app.savedTask(`One ${width}`).toMatchObject({ assignee_id: expect.any(String) })
    await app.savedTask(`Two ${width}`).toMatchObject({ assignee_id: expect.any(String) })
    await expect(bar).toHaveCount(0)
  }
})

test('a project that is tapped is one step to go back from', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const app = await newPerson(browser, server.url, { viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true })
  const { page } = app
  await app.signUp()
  await project(app)
  await page.getByRole('button', { name: 'Browse' }).tap()
  const steps = () => page.evaluate(() => history.length)
  const before = await steps()
  const link = page.locator('aside').getByRole('link', { name: 'Work' })
  await link.getByText('Work').tap()
  await expect(page.getByRole('heading', { name: 'Work', level: 1 })).toBeVisible()
  await page.waitForTimeout(300)
  expect(await steps()).toBe(before + 1)
  await expect(app.dialog).toHaveCount(0)
})

test('says so too for a task that stays in its group', async ({ app }) => {
  const work = await project(app)
  await app.api('PATCH', `/projects/${work}`, { view: { group: 'priority' } })
  for (const content of ['Apples', 'Bread', 'Cheese']) await app.addTask(content, { project_id: work, priority: 2 })
  await app.open(`/project/${work}`, 'Work')
  await expect(app.nameOf('Cheese')).toBeVisible()
  await app.drag(app.nameOf('Cheese'), app.nameOf('Apples'), { x: 10, y: 2 })
  await toast(app, 'have a fixed order').getByRole('button', { name: 'Show sections' }).click()
  await app.saved((state) => state.projects.find(({ id }) => id === work)!.view?.group ?? 'section').toBe('section')
})
