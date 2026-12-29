import { expect, test } from './app'

test('only loads the state again when it changed', async ({ app }) => {
  const { page } = app
  await app.addTask('Water plants')
  await app.open('/inbox', 'Inbox')
  await expect(page.getByText('Water plants')).toBeVisible()
  // Until everything is stored.
  await page.waitForTimeout(1000)
  const answers: number[] = []
  page.on('response', (response) => { if (response.url().endsWith('/api/state')) answers.push(response.status()) })
  await page.reload()
  await expect(page.getByText('Water plants')).toBeVisible()
  await expect.poll(() => answers.length).toBeGreaterThan(0)
  await page.waitForTimeout(500)
  expect(new Set(answers)).toEqual(new Set([304]))

  // A change from elsewhere still arrives, also after one of our own.
  await app.addTask('Feed cat')
  await expect(page.getByText('Feed cat')).toBeVisible()
  await page.getByRole('button', { name: 'Complete Water plants' }).click()
  await expect(page.getByText('Water plants', { exact: true })).toHaveCount(0)
  await expect.poll(() => app.task('Water plants')).toBeUndefined()
  await app.addTask('Mow lawn')
  await expect(page.getByText('Mow lawn')).toBeVisible()
  expect(answers).toContain(200)

  // It was changed while the app was closed.
  await page.waitForTimeout(1000)
  await page.goto('about:blank')
  const other = await page.context().request.post(app.url + '/api/tasks', { data: { content: 'Buy milk' } })
  expect(other.ok()).toBe(true)
  await page.goto(app.url + '/inbox')
  await expect(page.getByText('Buy milk')).toBeVisible()
  await expect(page.getByText('Mow lawn')).toBeVisible()
  await expect(page.getByText('Water plants', { exact: true })).toHaveCount(0)
})

test('shows many upcoming tasks bit by bit', async ({ app }) => {
  const { page } = app
  const day = (days: number) => page.evaluate((days) => {
    const date = new Date()
    date.setDate(date.getDate() + days)
    return date.toLocaleDateString('sv')
  }, days)
  const last = await day(9)
  const tasks = []
  for (let i = 0; i < 10; i++) {
    const due_date = await day(i)
    for (let n = 0; n < 40; n++) tasks.push({ task: { content: `Day ${i} task ${n}`, due_date }, comments: [] })
  }
  await app.api('POST', '/import', { projects: [{ id: crypto.randomUUID(), inbox: false, name: 'Busy', color: 'teal', layout: 'list', archived: false, sections: [], tasks }] })
  await app.open('/today', 'Today')
  await expect(page.getByText('Day 0 task 39', { exact: true })).toBeAttached()
  await page.locator('nav a[href="/upcoming"]').first().click()
  // Each day starts short, to keep the next ones within reach.
  await expect(page.getByText('Day 0 task 9', { exact: true })).toBeAttached()
  await expect(page.getByText('Day 0 task 10', { exact: true })).toHaveCount(0)
  await expect(page.getByText('Day 9 task 9', { exact: true })).toBeAttached()
  expect(await page.locator('main [data-task]').count()).toBeLessThanOrEqual(100)

  // Nothing grows on the way there, so it ends at the right place.
  await page.locator('.strip button').nth(9).click()
  await expect.poll(() => page.locator(`[id="${last}"]`).evaluate((section) => Math.round(section.getBoundingClientRect().top))).toBeLessThan(200)
  await expect(page.getByText('Day 9 task 0', { exact: true })).toBeInViewport()
  await page.locator(`[id="${last}"]`).getByRole('button', { name: 'Show 30 more' }).click()
  await expect(page.getByText('Day 9 task 39', { exact: true })).toBeAttached()
})
