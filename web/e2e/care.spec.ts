import { expect, test } from './app'

// It would answer instead of these tests.
test.use({ serviceWorkers: 'block' })

test('renaming a label to another one says that it joins them', async ({ app }) => {
  const { page, dialog } = app
  for (const [name, color] of [['home', 'teal'], ['house', 'red']]) await app.api('PUT', '/labels', { name, color, favorite: false })
  await app.addTask('Sweep', { labels: ['house'] })
  await app.open('/settings/labels', 'Settings')
  await page.getByRole('button', { name: 'Edit label house' }).click()
  await dialog.getByLabel('Name').fill('home')
  await expect(dialog.getByText('You already have “home”')).toBeVisible()
  await dialog.getByRole('button', { name: 'Join labels' }).click()
  await app.savedTask('Sweep').toMatchObject({ labels: ['home'] })
  // It looks like it did.
  await app.saved((state: any) => state.labels.map((label: any) => [label.name, label.color])).toEqual([['home', 'teal']])
})

test('the keyboard goes on after something is deleted', async ({ app }) => {
  const { page } = app
  for (const name of ['One', 'Two']) await app.api('POST', '/me/keys', { name, access: 'read', project_ids: null })
  await app.open('/settings/api', 'Settings')
  for (const [name, next] of [['One', 'Delete Two'], ['Two', 'New key']]) {
    await page.getByRole('button', { name: `Delete ${name}` }).focus()
    await page.keyboard.press('Enter')
    await app.sure('Delete key')
    await expect(page.getByRole('button', { name: `Delete ${name}` })).toHaveCount(0)
    await expect(page.getByRole('button', { name: next })).toBeFocused()
  }
  // Also when a form goes away.
  await page.keyboard.press('Enter')
  const cancel = page.getByRole('button', { name: 'Cancel' })
  await cancel.focus()
  await page.keyboard.press('Enter')
  await expect(cancel).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'New key' })).toBeFocused()
})

test('sharing keeps what is typed meanwhile', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.open(`/project/${id}`, 'Garden')
  let answer = () => {}
  const waits = new Promise<void>((done) => (answer = done))
  await page.route(`**/api/projects/${id}/members`, async (route) => {
    await waits
    await route.fulfill({ status: 204, headers: { 'x-wobbo': '1' } })
  })
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  const email = dialog.getByLabel('Email address')
  await email.fill('ben@example.com')
  await email.press('Enter')
  await expect(dialog.getByRole('button', { name: 'Add', exact: true })).toBeDisabled()
  await email.fill('carl@example.com')
  answer()
  await expect(page.getByText('Shared with ben@example.com')).toBeVisible()
  await expect(email).toHaveValue('carl@example.com')
})

test('a long text that could not be saved can be sent again', async ({ app }) => {
  const { page } = app
  await app.open('/admin/settings', 'Administration')
  await page.context().setOffline(true)
  const text = page.getByRole('textbox', { name: /^Announcement/ })
  await text.fill('The server moves on Sunday')
  await text.blur()
  const again = page.getByRole('button', { name: 'Save Announcement again' })
  await expect(again).toBeVisible()
  await expect(text).toHaveValue('The server moves on Sunday')
  await page.context().setOffline(false)
  await again.click()
  await expect(again).toHaveCount(0)
  const saved = async () => (await app.api('GET', '/admin/options')).options.announcement
  await expect.poll(saved).toBe('The server moves on Sunday')
  // Clicking on the name goes to the field, not to the button that resets it.
  await expect(page.getByRole('button', { name: 'Reset Announcement' })).toBeVisible()
  await page.getByText('Announcement', { exact: true }).click()
  await expect(text).toBeFocused()
  expect(await saved()).toBe('The server moves on Sunday')
})
