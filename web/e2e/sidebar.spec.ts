import { expect, test } from './app'

test('projects can be changed from the sidebar', async ({ app }) => {
  const { page, dialog } = app
  const nav = page.locator('aside')
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  await app.addTask('Paint', { project_id: id })
  await app.open('/today', 'Today')
  const link = nav.getByRole('link', { name: 'House' })
  const menu = page.locator('[popover]:popover-open')
  await link.click({ button: 'right' })
  await menu.getByRole('button', { name: 'Rename or edit…' }).click()
  await dialog.getByLabel('Name').fill('Home')
  await dialog.getByRole('button', { name: 'Save' }).click()
  // Stays where they were.
  await expect(nav.getByRole('link', { name: 'Home' })).toBeVisible()
  await expect(page).toHaveURL(/today$/)

  await nav.getByRole('link', { name: 'Home' }).click({ button: 'right' })
  await menu.getByRole('button', { name: 'Add to favorites' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.favorite).toBe(true)
  await app.open(`/project/${id}`, 'Home')
  await nav.getByRole('link', { name: 'Home' }).first().click({ button: 'right' })
  await menu.getByRole('button', { name: 'Delete' }).click()
  await dialog.getByRole('button', { name: 'Delete project' }).click()
  await expect(page).toHaveURL(/today$/)
  await expect(nav.getByRole('link', { name: 'Home' })).toHaveCount(0)
})

test('labels can be changed from the sidebar', async ({ app }) => {
  const { page, dialog } = app
  const nav = page.locator('aside')
  await app.addTask('Paint', { labels: ['home'] })
  await app.open('/label/home', 'home')
  const menu = page.locator('[popover]:popover-open')
  await nav.getByRole('link', { name: 'home' }).click({ button: 'right' })
  await menu.getByRole('button', { name: 'Rename or edit…' }).click()
  await dialog.getByLabel('Name').fill('house')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(page).toHaveURL(/label\/house$/)
  await nav.getByRole('link', { name: 'house' }).click({ button: 'right' })
  await menu.getByRole('button', { name: 'Delete' }).click()
  await dialog.getByRole('button', { name: 'Delete label' }).click()
  await expect(page).toHaveURL(/today$/)
  await app.savedTask('Paint').toMatchObject({ labels: [] })
})

test('the sidebar can be dark while the rest is light', async ({ app }) => {
  const { page } = app
  await page.emulateMedia({ colorScheme: 'light' })
  const brightness = (selector: string) => page.locator(selector).evaluate((element) => {
    const canvas = document.createElement('canvas').getContext('2d')!
    canvas.fillStyle = getComputedStyle(element).backgroundColor
    canvas.fillRect(0, 0, 1, 1)
    return canvas.getImageData(0, 0, 1, 1).data[1]
  })
  await app.open('/settings', 'Settings')
  await page.getByLabel('Dark sidebar').check()
  await expect.poll(() => brightness('aside')).toBeLessThan(70)
  expect(await brightness('main')).toBeGreaterThan(200)
  await app.saved((state) => state.user.settings.dark_sidebar).toBe(true)
  await page.screenshot({ path: 'test-results/dark-sidebar.png' })
  await page.reload()
  await expect.poll(() => brightness('aside')).toBeLessThan(70)
})

test('remembers what is folded', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  const { id: section_id } = await app.api('POST', `/projects/${id}/sections`, { name: 'Later' })
  await app.addTask('Paint', { project_id: id, section_id })
  const { id: parent_id } = await app.addTask('Clean', { project_id: id })
  await app.addTask('Sweep', { project_id: id, parent_id })
  await app.open(`/project/${id}`, 'House')
  await expect(app.row('Sweep')).toBeVisible()
  await page.getByRole('button', { name: /^Subtasks/ }).click()
  await page.getByRole('button', { name: 'Show tasks in Later' }).click()
  await expect(app.row('Sweep')).toHaveCount(0)
  await expect(app.row('Paint')).toHaveCount(0)
  await page.reload()
  await expect(app.row('Clean')).toBeVisible()
  await expect(app.row('Sweep')).toHaveCount(0)
  await expect(app.row('Paint')).toHaveCount(0)

  // Another default starts over.
  await app.open('/settings', 'Settings')
  await page.getByLabel('Subtasks in lists').selectOption('Folded')
  await page.getByLabel('Subtasks in lists').selectOption('Always shown')
  await page.getByLabel('Sections in lists').selectOption('Folded')
  await page.getByLabel('Sections in lists').selectOption('Shown')
  await app.open(`/project/${id}`, 'House')
  await expect(app.row('Sweep')).toBeVisible()
  await expect(app.row('Paint')).toBeVisible()
})

test('finds any emoji for a project', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.open(`/project/${id}`, 'Garden')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Look…' }).click()
  await dialog.getByRole('button', { name: 'All emoji' }).click()
  await expect(page.getByRole('button', { name: 'grinning face', exact: true })).toBeVisible()
  await page.screenshot({ path: 'test-results/emoji.png' })
  await page.getByLabel('Find an emoji').fill('sunflo')
  await page.getByLabel('Find an emoji').press('Enter')
  await expect(dialog.getByRole('button', { name: '🌻' })).toHaveAttribute('aria-pressed', 'true')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look).toMatchObject({ emoji: '🌻' })
})

test('finds a header for a project', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Bread', color: 'orange', layout: 'list' })
  await app.open(`/project/${id}`, 'Bread')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Look…' }).click()
  await page.screenshot({ path: 'test-results/look.png' })
  const form = page.getByRole('dialog', { name: 'Look of Bread' }), headers = page.getByRole('dialog', { name: 'Headers' })
  await form.getByRole('button', { name: 'More headers' }).click()
  await expect(headers.getByLabel('Find a header')).toBeFocused()
  await expect(headers.getByRole('button', { name: 'Mountains' }).locator('svg path').first()).toBeAttached()
  await page.waitForTimeout(400)
  await page.screenshot({ path: 'test-results/headers.png' })
  // Only closes the one on top.
  await page.keyboard.press('Escape')
  await expect(headers).toHaveCount(0)
  await form.getByRole('button', { name: 'More headers' }).click()
  await headers.getByLabel('Find a header').fill('supermarket')
  await headers.getByRole('button', { name: 'Groceries' }).click()
  await expect(headers).toHaveCount(0)
  await expect(form.getByRole('radio', { name: 'Groceries' })).toBeChecked()
  await form.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.projects.find((project) => project.id === id)?.look).toMatchObject({ header: 'groceries' })
  await expect(page.locator('main .header svg path').first()).toBeAttached()
})

test('priorities and dates can have other colors', async ({ app }) => {
  const { page, dialog } = app
  await page.emulateMedia({ colorScheme: 'light' })
  const due_date = await page.evaluate(() => { const day = new Date(Date.now() + 86_400_000); return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, '0')}-${String(day.getDate()).padStart(2, '0')}` })
  await app.addTask('Paint', { due_date })
  await app.open('/settings', 'Settings')
  await page.getByRole('button', { name: 'Customize…' }).click()
  await dialog.getByRole('radio', { name: 'Bright' }).check({ force: true })
  await app.saved((state) => state.user.settings.look?.signals?.tomorrow).toBe('#8a3ffc')
  await dialog.getByLabel('Tomorrow color').scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'test-results/signals.png' })
  await dialog.getByLabel('Tomorrow color').fill('#0000cc')
  await app.saved((state) => state.user.settings.look?.signals?.tomorrow).toBe('#0000cc')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Paint').getByText('Tomorrow')).toHaveCSS('color', 'rgb(0, 0, 204)')
  await app.open('/settings', 'Settings')
  await page.getByRole('button', { name: 'Customize…' }).click()
  await dialog.getByRole('button', { name: 'Back to normal: Tomorrow' }).click()
  await app.saved((state) => state.user.settings.look?.signals?.tomorrow).toBe(undefined)
})
