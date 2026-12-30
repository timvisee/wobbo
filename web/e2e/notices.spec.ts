import { expect, joinProject, test } from './app'

test('shows what others did, until it is read', async ({ app, browser }) => {
  const { page, dialog } = app
  const { id: project } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  await app.open(`/project/${project}`, 'Home')
  const bob = await joinProject(app, browser, project)
  const bell = page.getByRole('button', { name: /^Notifications/ })
  // Anna owns the project.
  await expect(bell).toHaveAccessibleName('Notifications, 1 unread')
  await bell.click()
  await expect(page.getByRole('button', { name: /Home\s*Bob joined this project/ })).toBeVisible()
  await page.keyboard.press('Escape')

  const { user } = await bob.api('GET', '/state')
  for (const content of ['Dishes', 'Bins']) await app.addTask(content, { project_id: project, assignee_id: user.id })
  const his = bob.page.getByRole('button', { name: /^Notifications/ })
  await expect(his).toHaveAccessibleName('Notifications, 2 unread')
  await his.click()
  const dishes = bob.page.getByRole('button', { name: /Dishes.*assigned this to you/s })
  await expect(dishes.getByLabel('Unread')).toBeVisible()
  await dishes.click()
  await expect(bob.page.locator('dialog[open]')).toContainText('Dishes')
  await bob.page.keyboard.press('Escape')
  await expect(his).toHaveAccessibleName('Notifications, 1 unread')
  // Opening the task in another way counts too.
  await bob.page.goto(`${app.url}/project/${project}`)
  await bob.page.getByText('Bins').first().click()
  await expect(his).toHaveAccessibleName('Notifications')
  await expect.poll(async () => (await bob.api('GET', '/state')).unread).toEqual([])
  await expect(dialog).toHaveCount(0)

  await bell.click()
  await page.getByRole('button', { name: 'Mark all as read' }).click()
  await expect(page.getByRole('button', { name: 'Mark all as read' })).toHaveCount(0)
  await page.reload()
  await expect(bell).toHaveAccessibleName('Notifications')
})

test('can be found and used on a phone', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 390, height: 760 })
  await app.open('/today', 'Today')
  await page.getByRole('button', { name: 'Open menu' }).click()
  await page.getByRole('button', { name: 'Notifications' }).click()
  await expect(page.getByText('All quiet')).toBeVisible()
  await page.getByRole('link', { name: 'Notification settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Open menu' })).toHaveAttribute('aria-expanded', 'false')
})
