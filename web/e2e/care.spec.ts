import { day, expect, test } from './app'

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
  await expect(page.getByRole('button', { name: /^Reset.*Announcement/ })).toBeVisible()
  await page.getByText('Announcement', { exact: true }).click()
  await expect(text).toBeFocused()
  expect(await saved()).toBe('The server moves on Sunday')
})

test('long names and words stay on the screen', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 390, height: 780 })
  const word = 'Donaudampfschifffahrtsgesellschaftskapitänskajütenschlüssel'
  const { id: project_id } = await app.api('POST', '/projects', { name: word, color: 'teal', layout: 'list' })
  await app.addTask(word + word, { project_id, due_date: await day(app, 0), labels: [word.slice(0, 50)] })
  const fits = () => expect.poll(() => page.evaluate(() => [...document.querySelectorAll('main [data-task], main [data-task] *, dialog[open] .content > *')].filter((element) => element.checkVisibility() && element.getBoundingClientRect().right > innerWidth + 1).length)).toBe(0)
  await app.open('/today', 'Today')
  await expect(app.row(word)).toBeVisible()
  await fits()
  await app.open(`/project/${project_id}`, word)
  await page.getByRole('button', { name: 'Share' }).first().click()
  await expect(app.dialog.getByLabel('Email address')).toBeVisible()
  await fits()
})

test('sharing says what is wrong next to the field, and invites keep the keyboard', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.open(`/project/${id}`, 'Garden')
  await page.getByRole('button', { name: 'Share' }).first().click()
  await dialog.getByLabel('Email address').fill('nobody@example.com')
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(dialog.getByRole('alert')).toContainText('There is no account with this email address')
  await dialog.getByLabel('Email address').fill('no')
  await expect(dialog.getByRole('alert')).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Create an invite link' }).click()
  await expect(dialog.getByLabel('Expires')).toBeFocused()
  await dialog.getByRole('button', { name: 'Create link' }).click()
  await expect(dialog.getByText('Works once')).toBeVisible()
  await expect(dialog.getByRole('button', { name: /Copy/ })).toBeFocused()
})

test('deleting all completed tasks includes those that aren’t shown yet', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  await page.evaluate(async (today) => {
    const send = (path: string, body: unknown) => fetch('/api' + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
    for (let i = 0; i < 205; i++) {
      const { id } = await (await send('/tasks', { content: `Task ${i}` })).json()
      await send(`/tasks/${id}/complete`, { today })
    }
  }, today)
  await app.open('/completed', 'Completed')
  await expect(page.getByRole('button', { name: 'Show more' })).toBeVisible()
  await page.getByRole('button', { name: 'Delete all' }).click()
  await expect(app.dialog.getByText('Delete 205 completed tasks?')).toBeVisible()
  await app.sure('Delete tasks')
  await expect(page.getByText('Nothing completed yet')).toBeVisible()
  await expect.poll(async () => (await app.api('GET', '/trash')).length, { timeout: 20_000 }).toBe(205)
})

test('projects with the same name don’t get in the way of typing', async ({ app }) => {
  const { page } = app
  for (const color of ['teal', 'red']) await app.api('POST', '/projects', { name: 'Duo', color, layout: 'list' })
  await app.open('/today', 'Today')
  await page.keyboard.press('q')
  const field = page.getByRole('dialog').getByLabel('Task name')
  await field.pressSequentially('Paint door #Du')
  await expect(page.getByRole('option', { name: /Duo/ })).toHaveCount(1)
  await field.press('Enter')
  await expect(field).toHaveValue('Paint door #Duo ')
  await field.press('Enter')
  await expect.poll(async () => !!(await app.task('Paint door'))).toBe(true)
})

test('undo right after a click is for that task', async ({ app }) => {
  const { page } = app
  for (const name of ['Two', 'Three']) await app.addTask(name, { due_date: await day(app, 0) })
  await app.open('/today', 'Today')
  await page.getByRole('button', { name: 'Complete Two' }).click()
  await expect(page.getByText('Three')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Complete Two' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Complete Three' }).click()
  await page.keyboard.press('z')
  await page.waitForTimeout(700)
  await expect(page.getByRole('button', { name: 'Complete Three' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Complete Two' })).toHaveCount(0)
})
