import { expect, newPerson, test } from './app'

test('asks on top of an open task, and goes back to it', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.addTask('Pack books')
  await app.api('POST', `/tasks/${id}/comments`, { content: 'Ask for boxes' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Pack books').click()
  const remove = dialog.first().getByLabel('Delete comment')
  await remove.click()
  const question = page.getByRole('dialog', { name: 'Delete this comment?' })
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(question).toHaveCount(0)
  await expect(remove).toBeFocused()
  // The back button closes only the question.
  await remove.click()
  await expect(question).toBeVisible()
  await page.goBack()
  await expect(question).toHaveCount(0)
  await expect(remove).toBeVisible()
  await remove.click()
  await app.sure('Delete comment')
  await expect(page.getByText('Ask for boxes')).toHaveCount(0)
  await expect(dialog).toHaveCount(1)
  // The keyboard still works in the task.
  await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('dialog'))).toBe(true)
})

test('copes with what changes while it asks', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.addTask('Rake', { project_id: id })
  const ask = async () => {
    await app.open(`/project/${id}`, 'Garden')
    await page.getByLabel('Project actions').or(page.getByLabel(/^Actions for Garden/)).first().click()
    await page.getByRole('button', { name: 'Delete', exact: true }).click()
    await expect(page.getByRole('dialog', { name: 'Delete “Garden”?' })).toBeVisible()
  }
  await ask()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.getByRole('heading', { name: 'Garden', level: 1 })).toBeVisible()
  await ask()
  await app.api('DELETE', `/projects/${id}`)
  await expect(page.getByRole('heading', { name: 'Garden', level: 1 })).toHaveCount(0)
  await app.sure('Delete project')
  await expect(app.dialog).toHaveCount(0)
  await expect(page.getByRole('status').filter({ hasText: /couldn|error/i })).toHaveCount(0)
})

test('takes someone out of a project, on top of the dialog', async ({ app, browser }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  const { token } = await app.api('POST', '/invites')
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`)
  const invite = await app.api('POST', `/projects/${id}/invites`)
  await ben.api('POST', `/invites/${invite.token}/accept`)
  await app.page.goto(`${app.url}/project/${id}`)
  await app.page.getByRole('button', { name: 'Share', exact: true }).click()
  await app.dialog.getByLabel('Actions for Ben').click()
  await app.dialog.getByRole('button', { name: 'Remove from project…' }).click()
  // On top of the dialog that it was asked from, which stays.
  await app.sure('Remove Ben')
  await expect(app.dialog).toHaveCount(1)
  await expect(app.dialog.getByLabel('Actions for Ben')).toHaveCount(0)
  await expect.poll(async () => (await ben.state()).projects.some((project) => project.id === id)).toBe(false)
  await ben.page.context().close()
})
