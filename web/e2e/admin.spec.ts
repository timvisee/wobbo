import { expect, newPerson, PASSWORD, test, type App } from './app'
import type { Browser } from '@playwright/test'

/** Someone else with an account. */
async function ben(app: App, browser: Browser) {
  const { token } = await app.api('POST', '/invites')
  const person = await newPerson(browser, app.url)
  await person.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(async () => person.open('/today', 'Today'))
  return person
}

test('closes the server for others, who lose nothing', async ({ app, browser }) => {
  const other = await ben(app, browser)
  // Typing is interrupted, not thrown away.
  await other.page.keyboard.press('q')
  await other.dialog.getByLabel('Task name').fill('Half')
  await app.open('/admin/maintenance', 'Administration')
  await expect(app.page.getByLabel('Message for everyone else')).toHaveCount(0)
  await app.page.getByRole('button', { name: 'Close the server…' }).click()
  await app.dialog.getByLabel('Message for everyone else').fill('Back at noon')
  await app.dialog.getByRole('button', { name: 'Close the server' }).click()
  await expect(app.page.getByText('The server is closed.')).toBeVisible()
  await expect(other.page.getByRole('heading', { name: 'taking a short break' })).toBeVisible()
  await expect(other.page.getByText('Back at noon')).toBeVisible()
  await other.page.keyboard.press('Escape')
  await expect(other.page.getByRole('heading', { name: 'taking a short break' })).toBeVisible()
  await other.page.reload()
  await expect(other.page.getByRole('heading', { name: 'taking a short break' })).toBeVisible()

  // What an administrator changes elsewhere waits too, which doesn't get in the
  // way of opening the server again.
  await app.page.getByRole('link', { name: 'Inbox' }).click()
  await app.quickAdd('Waits for noon')
  await expect(app.page.getByText('1 change is saved on this device until then')).toBeVisible()
  await app.page.getByRole('link', { name: 'administration', exact: true }).click()
  await app.page.getByRole('button', { name: 'Open the server' }).click()
  await expect(other.page.getByRole('heading', { name: 'taking a short break' })).toHaveCount(0)
  await app.savedTask('Waits for noon').not.toBeNull()
  await other.quickAdd('Works again')
  await other.savedTask('Works again').not.toBeNull()
  await other.page.context().close()
})

test('links back from the sign-in page', async ({ app, browser }) => {
  const visitor = await newPerson(browser, app.url)
  await visitor.page.goto(app.url)
  await expect(visitor.page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(visitor.page.locator('.back')).toHaveCount(0)

  await app.page.goto(app.url + '/admin/settings')
  await app.page.getByRole('textbox', { name: 'Back link on the sign-in page' }).fill('https://www.example.com/apps')
  await app.page.getByRole('textbox', { name: 'Back link on the sign-in page' }).press('Tab')
  await expect(app.page.getByRole('textbox', { name: 'Text of the back link' })).toHaveAttribute('placeholder', 'Back to example.com')
  await visitor.page.reload()
  await expect(visitor.page.getByRole('link', { name: 'Back to example.com' })).toHaveAttribute('href', 'https://www.example.com/apps')

  await app.page.getByRole('textbox', { name: 'Text of the back link' }).fill('Our apps')
  await app.page.getByRole('textbox', { name: 'Text of the back link' }).press('Tab')
  await expect(app.page.getByText('Saved').first()).toBeVisible()
  await expect.poll(async () => (await app.api('GET', '/auth')).back_text).toBe('Our apps')
  await visitor.page.reload()
  await expect(visitor.page.getByRole('link', { name: 'Our apps' })).toBeVisible()
  await visitor.page.context().close()
})

test('explains on the sign-in page that it is closed', async ({ app, browser }) => {
  const other = await ben(app, browser)
  await app.api('PATCH', '/admin/options', { maintenance: true, name: 'Our home', sign_in_text: 'Ask Anna for an account, see https://example.com/help' })
  const visitor = await newPerson(browser, app.url)
  await visitor.page.goto(app.url)
  await expect(visitor.page.getByRole('heading', { name: 'Sign in to Our home' })).toBeVisible()
  await expect(visitor.page.getByText('Closed for maintenance.')).toBeVisible()
  await expect(visitor.page.getByText('Ask Anna for an account')).toBeVisible()
  await expect(visitor.page.getByRole('link', { name: /example.com/ })).toHaveAttribute('href', 'https://example.com/help')
  await visitor.page.getByLabel('Email').fill('ben@example.com')
  await visitor.page.getByLabel('Password').fill(PASSWORD)
  await visitor.page.getByRole('button', { name: 'Sign in' }).click()
  await expect(visitor.page.getByRole('alert')).toContainText('being worked on')
  await visitor.signIn()
  await expect(visitor.page.getByText('Only administrators can use this now')).toBeVisible()
  await visitor.page.context().close()
  await other.page.context().close()
})

test('changes settings for everyone', async ({ app, browser }) => {
  const { page } = app
  const other = await ben(app, browser)
  await app.open('/admin/settings', 'Administration')
  await page.getByLabel(/^Announcement/).fill('Dinner at six')
  await page.getByLabel(/^Announcement/).blur()
  await expect(other.page.getByText('Dinner at six')).toBeVisible()
  await other.page.getByRole('button', { name: 'Dismiss' }).click()
  await expect(other.page.getByText('Dinner at six')).toHaveCount(0)

  // Only for those who didn't choose.
  await app.api('PATCH', '/me', { settings: { accent: 'rose' } })
  const accent = (page: App['page']) => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent'))
  const own = await accent(other.page)
  await page.getByLabel('Theme', { exact: false }).first().selectOption('dark')
  await expect(other.page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.getByRole('radiogroup', { name: 'Color' }).getByTitle('Blue').click()
  await expect(page.getByRole('radio', { name: 'Blue' })).toBeChecked()
  await expect.poll(() => accent(other.page)).not.toBe(own)

  // Wrong values don't stay on screen.
  const days = page.getByLabel(/^Days in the trash/)
  await days.fill('7')
  await days.blur()
  await expect.poll(async () => (await app.api('GET', '/admin/options')).options.keep_deleted_days).toBe(7)
  await other.open('/trash', 'Trash')
  await expect(other.page.getByText('kept here for 7 days')).toBeVisible()
  await page.getByRole('button', { name: /^Reset.*: Days in the trash/ }).click()
  await expect(days).toHaveValue('30')
  await page.getByLabel(/^Wrong passwords/).fill('3')
  await page.getByLabel(/^Minutes to wait/).fill('7')
  await page.getByLabel(/^Minutes to wait/).blur()
  await expect.poll(async () => (await app.api('GET', '/admin/options')).options).toMatchObject({ max_wrong: 3, wait_minutes: 7 })
  await page.getByRole('link', { name: 'Audit log' }).click()
  await expect(page.getByRole('cell', { name: 'Changed keep deleted days from 7 to 30' })).toBeVisible()
  await other.page.context().close()
})

test('manages people', async ({ app, browser }) => {
  const { page } = app
  const other = await ben(app, browser)
  await app.open('/admin/people', 'Administration')
  const row = page.getByRole('listitem').filter({ hasText: 'ben@example.com' })
  await page.getByLabel('Find someone').fill('ben')
  await expect(page.getByText('anna@example.com')).toHaveCount(0)
  await row.getByLabel('Actions for Ben').click()
  await page.getByRole('button', { name: 'Sign out everywhere' }).click()
  await expect(other.page.getByLabel('Password')).toBeVisible()
  await row.getByLabel('Actions for Ben').click()
  await page.getByRole('button', { name: 'Disable account' }).click()
  await expect(row.getByText('Disabled')).toBeVisible()
  // Next to other things in the menu, so a mistake is easily made.
  await app.undo()
  await expect(row.getByText('Disabled')).toHaveCount(0)
  await row.getByLabel('Actions for Ben').click()
  await page.getByRole('button', { name: 'Disable account' }).click()
  await expect(row.getByText('Disabled')).toBeVisible()
  await row.getByLabel('Actions for Ben').click()
  await page.getByRole('button', { name: 'Delete account…' }).click()
  await expect(app.dialog.getByRole('button', { name: 'Delete account' })).toBeDisabled()
  await app.dialog.getByLabel('Type ben@example.com to confirm').fill('ben@example.com')
  await app.dialog.getByRole('button', { name: 'Delete account' }).click()
  await expect(page.getByText('Nobody matches this.')).toBeVisible()
  await other.page.context().close()
})

test('loads again after the connection was gone', async ({ app }) => {
  const { page } = app
  await app.open('/admin', 'Administration')
  await page.context().setOffline(true)
  await page.getByRole('link', { name: 'Settings', exact: true }).last().click()
  await expect(page.getByText('This couldn’t be loaded')).toBeVisible()
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByText('This couldn’t be loaded')).toBeVisible()
  // By itself.
  await page.context().setOffline(false)
  await expect(page.getByLabel(/^Announcement/)).toBeVisible({ timeout: 12_000 })
})

test('makes backups and shows how much happens', async ({ app }) => {
  const { page } = app
  await app.addTask('Counted')
  await app.api('PATCH', '/admin/options', { backup_days: 0 })
  await app.open('/admin/maintenance', 'Administration')
  const backups = page.getByRole('link', { name: 'Download the backup' })
  // There can be one already, which moves down when the next one is there.
  const before = (await app.api<{ backups: unknown[] }>('GET', '/admin/jobs')).backups.length
  await page.getByRole('button', { name: 'Run now: Back up' }).click()
  await expect(page.getByText(/Saved backup-.+-\d+-\d+\.db/)).toBeVisible()
  await expect(backups).toHaveCount(before + 1)
  const download = page.waitForEvent('download')
  await page.getByRole('link', { name: 'Download the backup' }).first().click()
  expect((await download).suggestedFilename()).toMatch(/^backup-.*\.db$/)

  await page.getByRole('link', { name: 'Overview' }).click()
  await expect(page.getByText('Automatic backups are turned off.')).toBeVisible()
  const chart = page.getByRole('img', { name: /Activity per day/ })
  await chart.focus()
  await expect(chart.getByText('1 change')).toBeVisible()
  await page.getByLabel('What to count').selectOption('completed')
  await chart.focus()
  await expect(chart.getByText('0 completed')).toBeVisible()
  await page.keyboard.press('Control+k')
  await app.dialog.getByRole('combobox').or(app.dialog.getByRole('searchbox')).first().fill('backup')
  await app.dialog.getByText('Maintenance').click()
  await expect(page.getByRole('heading', { name: 'Backups' })).toBeVisible()
})

test('goes back to a backup', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('Old')
  await app.open('/admin/maintenance', 'Administration')
  // There can be one already, from when the server started.
  const backups = async (): Promise<number> => (await app.api('GET', '/admin/jobs')).backups.length
  const before = await backups()
  // Not in the same second as that one.
  await page.waitForTimeout(1100)
  await page.getByRole('button', { name: 'Run now: Back up' }).click()
  await expect(page.getByRole('button', { name: /^Restore the backup of/ })).toHaveCount(before + 1)
  await app.addTask('New')
  await page.getByRole('button', { name: /^Restore the backup of/ }).first().click()
  await expect(dialog.getByRole('row', { name: 'Tasks 2 1' })).toBeVisible()
  await expect(dialog.getByRole('note')).toHaveCount(0)
  await page.waitForTimeout(400)
  await page.screenshot({ path: 'test-results/restore.png' })
  const restore = dialog.getByRole('button', { name: 'Back up and restore' })
  await expect(restore).toBeDisabled()
  const password = dialog.getByLabel('Your password, to confirm')
  await password.fill('not this one')
  await restore.click()
  await expect(dialog.getByRole('alert')).toContainText('wrong')
  await password.fill(PASSWORD)
  await restore.click()
  await app.closed()
  await expect(page.getByText(/^Everything is as it was at/)).toBeVisible()
  await expect.poll(async () => (await app.state()).tasks.map((task: { content: string }) => task.content)).toEqual(['Old'])

  // And back again.
  await expect(page.getByRole('heading', { name: 'Made before restoring' })).toBeVisible()
  await page.setViewportSize({ width: 390, height: 780 })
  await page.getByRole('button', { name: /^Restore the copy of/ }).scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'test-results/restore-phone.png' })
  await page.getByRole('button', { name: /^Restore the copy of/ }).click()
  await password.fill(PASSWORD)
  await restore.click()
  await app.closed()
  await expect.poll(async () => (await app.state()).tasks.length).toBe(2)
})

test('shows who did what', async ({ app, browser }) => {
  const { page } = app
  const other = await ben(app, browser)
  const visitor = await newPerson(browser, app.url)
  await visitor.page.goto(app.url)
  await visitor.page.getByLabel('Email').fill('ben@example.com')
  await visitor.page.getByLabel('Password').fill('not this one')
  await visitor.page.getByRole('button', { name: 'Sign in' }).click()
  await expect(visitor.page.getByRole('alert')).toBeVisible()
  await app.open('/admin/people', 'Administration')
  await page.getByLabel('Actions for Ben').click()
  await page.getByRole('link', { name: 'Show in the log' }).click()
  const rows = page.locator('tbody tr')
  await expect(rows).toHaveCount(2)
  await expect(rows.first()).toContainText('Failed to sign in')
  await expect(rows.first()).toContainText('127.0.0.1')
  await page.getByLabel('Search the log').fill('invite')
  await expect(rows).toHaveCount(1)
  await page.getByLabel('Who: Ben').click()
  await page.getByLabel('Find someone').fill('ann')
  await page.getByRole('button', { name: 'anna@example.com' }).click()
  await expect(rows.first()).toContainText('Created an invite for an account, to use once')
  await page.getByLabel('What happened').selectOption('server')
  await expect(page.getByText('Nothing found')).toBeVisible()
  await page.getByLabel('Search the log').fill('')
  await page.getByLabel('What happened').selectOption('')
  const download = page.waitForEvent('download')
  await page.getByRole('link', { name: 'Download' }).click()
  expect((await download).suggestedFilename()).toBe('wobbo-log.csv')
  await visitor.page.context().close()
  await other.page.context().close()
})

// These replace answers in the page itself, as not all browsers let tests do that
// for requests that go through a service worker.
test('works with very many people', async ({ app }) => {
  const { page } = app
  await page.addInitScript(() => {
    const real = window.fetch
    const account = (i: number) => ({ id: `u${i}`, email: `person${i}@example.com`, name: `Person ${i}`, is_admin: false, disabled: false, has_sso: false, created_at: 1, last_active_at: 1, sessions: 1, projects: 1, open_tasks: 1, completed: 1 })
    window.fetch = async (input, init) => {
      const url = new URL(input instanceof Request ? input.url : input, location.href)
      const response = await real(input, init)
      if (url.pathname !== '/api/admin/users') return response
      const offset = Number(url.searchParams.get('offset') ?? 0)
      const one = !!url.searchParams.get('q')
      const users = one ? [account(77_777)] : Array.from({ length: 50 }, (_, i) => account(offset + i))
      return new Response(JSON.stringify({ users, total: one ? 1 : 100_000, password_login: true, admin_by_group: false }), response)
    }
  })
  await app.open('/admin/people', 'Administration')
  await expect(page.getByText('Showing 50 of 100,000')).toBeVisible()
  await page.getByRole('button', { name: 'Show more' }).click()
  await expect(page.getByText('Showing 100 of 100,000')).toBeVisible()
  await page.getByLabel('Find someone').fill('77777')
  await expect(page.getByText('person77777@example.com')).toBeVisible()
  await expect(page.getByText('Showing')).toHaveCount(0)
})

test('finds people in a large project', async ({ app }) => {
  const { page, dialog } = app
  await page.addInitScript(() => {
    const real = window.fetch
    window.fetch = async (input, init) => {
      const url = new URL(input instanceof Request ? input.url : input, location.href)
      // Always ask for all of it, not only for what changed.
      const headers = new Headers(init?.headers)
      if (url.pathname === '/api/state') headers.delete('if-none-match')
      const response = await real(input, { ...init, headers })
      if (url.pathname !== '/api/state' || response.status !== 200) return response
      const state = await response.json()
      for (const { id } of state.projects) for (let i = 0; i < 3000; i++) state.members[id].push({ id: `u${i}`, name: `Person ${i}`, email: `p${i}@example.com` })
      return new Response(JSON.stringify(state), response)
    }
  })
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Everyone', color: 'teal', layout: 'list' })
  await app.addTask('Assign me', { project_id })
  await app.open(`/project/${project_id}`, 'Everyone')
  await app.nameOf('Assign me').click()
  await dialog.getByRole('button', { name: /Assign$/ }).click()
  await expect(page.getByText('2951 more, type to find them')).toBeVisible()
  await page.getByLabel('Find someone').fill('p2999')
  await expect(page.getByRole('button', { name: 'Person 2999' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Person 1', exact: true })).toHaveCount(0)
})
