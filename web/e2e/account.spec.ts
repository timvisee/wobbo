import { expect, newPerson, PASSWORD, test } from './app'

test('deletes your own account, after telling what happens', async ({ app, browser }) => {
  const { token } = await app.api('POST', '/invites')
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(async () => ben.open('/today', 'Today'))
  const { id } = await ben.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  const invite = await ben.api('POST', `/projects/${id}/invites`)
  await app.api('POST', `/invites/${invite.token}/accept`)

  const { page } = ben
  await ben.open('/settings/account', 'Settings')
  await page.getByRole('button', { name: 'Delete my account…' }).click()
  await expect(ben.dialog.getByText('Garden to Anna')).toBeVisible()
  const button = ben.dialog.getByRole('button', { name: 'Delete my account' })
  await expect(button).toBeDisabled()
  await ben.dialog.getByLabel('Your password, to confirm').fill('not this one')
  await button.click()
  await expect(ben.dialog.getByRole('alert')).toHaveText('Your current password is wrong')
  await ben.dialog.getByLabel('Your password, to confirm').fill(PASSWORD)
  await button.click()
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible()
  await expect(page.getByText('Your account is deleted')).toBeVisible()
  await page.context().close()

  await app.open('/settings/account', 'Settings')
  await expect(app.page.getByRole('link', { name: /^Garden/ })).toBeVisible()
  // Nobody else can look after the server now.
  await app.page.getByRole('button', { name: 'Delete my account…' }).click()
  await expect(app.dialog.getByText('You are the only administrator')).toBeVisible()
  await expect(app.dialog.getByRole('textbox')).toHaveCount(0)
})

test('tells administrators at a glance how the server is doing', async ({ app }) => {
  const { page } = app
  // The first one is made right after the server starts.
  await expect.poll(async () => (await app.api('GET', '/admin/jobs')).backups.length).toBe(1)
  await app.open('/admin', 'Administration')
  await expect(page.getByRole('heading', { name: 'Everything is fine' })).toBeVisible()
  await expect(page.getByRole('listitem').filter({ hasText: 'Backups' })).toContainText('1 kept')
  await expect(page.getByRole('listitem').filter({ hasText: 'Storage' })).toContainText('free of')
  await app.api('PATCH', '/admin/options', { backup_days: 0 })
  await page.reload()
  await expect(page.getByRole('heading', { name: '1 thing needs your attention' })).toBeVisible()
  const first = page.getByRole('listitem').filter({ has: page.getByRole('img', { name: 'Needs attention' }) })
  await expect(first).toContainText('Automatic backups are turned off.')
  await first.getByRole('link', { name: 'Backups' }).click()
  await expect(page.getByLabel('Make one automatically')).toHaveValue('0')
})
