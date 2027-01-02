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
  // Closing it goes back in the history, which would stop the next page from loading.
  await expect(bob.page).not.toHaveURL(/task=/)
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

test('tells who was added to a project, and who owns it now', async ({ app, browser }) => {
  const { page, dialog } = app
  const { id: first } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const { id } = await app.api('POST', '/projects', { name: 'Trip', color: 'teal', layout: 'list' })
  const bob = await joinProject(app, browser, first)
  const his = bob.page.getByRole('button', { name: /^Notifications/ })
  await app.open(`/project/${id}`, 'Trip')
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await dialog.getByRole('button', { name: 'Add Bob' }).click()
  await expect(his).toHaveAccessibleName('Notifications, 1 unread')
  await his.click()
  await bob.page.getByRole('button', { name: /Trip\s*Anna added you to this project/ }).click()
  await expect(bob.page.getByRole('heading', { name: 'Trip', level: 1 })).toBeVisible()
  await expect(his).toHaveAccessibleName('Notifications')

  await dialog.getByLabel('Actions for Bob').click()
  await page.screenshot({ path: 'test-results/owner-menu.png' })
  await dialog.getByRole('button', { name: 'Make owner…' }).click()
  await page.screenshot({ path: 'test-results/owner-question.png' })
  await app.sure('Make owner')
  await expect(dialog.getByText('Only Bob can add people')).toBeVisible()
  await expect(dialog.getByLabel('Actions for Bob')).toHaveCount(0)
  await his.click()
  await expect(bob.page.getByRole('button', { name: /Trip\s*Anna made you the owner of this project/ })).toBeVisible()
  await bob.page.screenshot({ path: 'test-results/owner-notice.png' })
  await bob.page.keyboard.press('Escape')
  await bob.page.getByRole('button', { name: 'Share', exact: true }).click()
  await expect(bob.page.getByLabel('Actions for Anna')).toBeVisible()
  await bob.page.context().close()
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

test('opens from the search, also when the sidebar is hidden', async ({ app }) => {
  const { page } = app
  const fromSearch = async () => {
    await page.getByRole('combobox', { name: 'Search' }).fill('notif')
    await page.getByRole('option', { name: /^Notifications/ }).first().click()
    await expect(page.getByText('All quiet')).toBeVisible()
  }
  await page.keyboard.press('/')
  await fromSearch()
  // It keeps the keyboard focus.
  await page.keyboard.press('Escape')
  await expect(page.getByText('All quiet')).toHaveCount(0)
  await page.keyboard.press('g')
  await page.keyboard.press('n')
  await expect(page.getByText('All quiet')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Hide sidebar' }).click()
  await page.keyboard.press('/')
  await fromSearch()
  await page.keyboard.press('Escape')
  await page.setViewportSize({ width: 390, height: 760 })
  await page.getByRole('button', { name: 'Search' }).last().click()
  await fromSearch()
})
