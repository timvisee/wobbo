import { day, expect, newPerson, test, type App } from './app'

const activity = (app: App) => app.dialog.locator('.activity li')

test('shows what happened to a task and in all projects', async ({ app, browser }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const { token } = await app.api('POST', `/projects/${project.id}/invites`)
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(() => {})
  await expect.poll(async () => (await app.state()).members[project.id].length).toBe(2)
  const { id } = await app.addTask('Paint the fence', { project_id: project.id })
  await app.addTask('Private thing')

  await app.open(`/project/${project.id}`, 'Home')
  await app.nameOf('Paint the fence').click()
  await expect(activity(app)).toHaveCount(0)
  await app.dialog.getByRole('button', { name: 'Activity' }).click()
  await expect(activity(app)).toHaveText(/^You added it just now$/)

  // Someone else changes it, which shows up right away.
  await ben.api('PATCH', `/tasks/${id}`, { due_date: await day(app, 1), priority: 1 })
  await expect(activity(app).first()).toHaveText(/^Ben scheduled it for tomorrow and set its priority to urgent just now$/)
  await expect(activity(app).first().locator('time')).toHaveAttribute('title', /\d{4}/)
  await ben.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await expect(app.dialog).toHaveCount(0)

  // Everything, from the menu of the project.
  await page.getByRole('button', { name: 'Project actions' }).click()
  await page.getByRole('button', { name: 'Activity', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Activity', level: 1 })).toBeVisible()
  const entries = page.locator('main li')
  await expect(entries).toHaveCount(3)
  await page.getByLabel('Project', { exact: true }).selectOption('All projects')
  await expect(entries).toHaveCount(4)
  await expect(page).toHaveURL(/\/activity$/)
  await page.getByLabel('Person', { exact: true }).selectOption('Ben')
  await expect(entries).toHaveCount(2)
  await expect(entries.first()).toContainText('Ben completed it')
  // A completed task opens, and has its history too.
  await entries.first().getByRole('button', { name: 'Paint the fence' }).click()
  await expect(app.dialog.getByRole('heading', { name: 'Paint the fence' })).toBeVisible()
  await app.dialog.getByRole('button', { name: 'Activity' }).click()
  await expect(activity(app)).toHaveCount(3)
  await page.keyboard.press('Escape')

  // Others don't see what isn't theirs.
  await ben.open('/activity', 'Activity')
  await expect(ben.page.locator('main li')).toHaveCount(3)
  await expect(ben.page.locator('main')).not.toContainText('Private thing')

  // A deleted one is in the trash.
  await page.getByLabel('Person', { exact: true }).selectOption('Everyone')
  await app.api('DELETE', `/tasks/${(await app.task('Private thing'))!.id}`)
  await expect(entries.first()).toContainText('You deleted it')
  await entries.first().getByRole('button', { name: 'Private thing' }).click()
  await expect(page.getByRole('heading', { name: 'Trash', level: 1 })).toBeVisible()
  await ben.page.context().close()
})

test('needs a connection, and knows when offline changes were made', async ({ app }) => {
  const { page } = app
  await app.addTask('Water plants')
  await app.addTask('Call')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Call')).toBeVisible()
  await app.nameOf('Water plants').click()
  await app.dialog.getByRole('button', { name: 'Activity' }).click()
  await expect(activity(app)).toHaveCount(1)
  await page.keyboard.press('Escape')

  await page.context().setOffline(true)
  await app.nameOf('Call').click()
  await app.dialog.getByRole('button', { name: 'Activity' }).click()
  await expect(app.dialog.getByText("You can see this when you're connected again.")).toBeVisible()
  await page.keyboard.press('Escape')
  await app.nameOf('Water plants').click()
  await app.dialog.getByRole('button', { name: 'Activity' }).click()
  await expect(app.dialog.getByText('From when you were last connected.')).toBeVisible()
  await expect(activity(app)).toHaveText(/You added it/)
  await page.keyboard.press('Escape')

  await app.row('Water plants').getByRole('button', { name: /^Complete/ }).click()
  const done = Date.now()
  await page.waitForTimeout(6000)
  await page.context().setOffline(false)
  await expect.poll(async () => (await app.api('GET', '/activity')).items.length, { timeout: 20_000 }).toBe(3)
  const { items } = await app.api('GET', '/activity')
  const at = items.find(({ kind }: { kind: string }) => kind === 'completed').at
  expect(Math.abs(at - done)).toBeLessThan(3000)
})
