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
  await app.page.getByLabel('Message for everyone else').fill('Back at noon')
  await app.page.getByRole('button', { name: 'Close the server' }).click()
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

test('explains on the sign-in page that it is closed', async ({ app, browser }) => {
  const other = await ben(app, browser)
  await app.api('PATCH', '/admin/options', { maintenance: true, name: 'Our home' })
  const visitor = await newPerson(browser, app.url)
  await visitor.page.goto(app.url)
  await expect(visitor.page.getByRole('heading', { name: 'Sign in to Our home' })).toBeVisible()
  await expect(visitor.page.getByText('Closed for maintenance.')).toBeVisible()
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
  await page.getByLabel(/^Color/).selectOption('blue')
  await expect.poll(() => accent(other.page)).not.toBe(own)

  // Wrong values don't stay on screen.
  const days = page.getByLabel(/^Days in the trash/)
  await days.fill('7')
  await days.blur()
  await expect.poll(async () => (await app.api('GET', '/admin/options')).options.keep_deleted_days).toBe(7)
  await other.open('/trash', 'Trash')
  await expect(other.page.getByText('kept here for 7 days')).toBeVisible()
  await page.getByRole('button', { name: 'Reset Days in the trash' }).click()
  await expect(days).toHaveValue('30')
  await page.getByRole('link', { name: 'Log' }).click()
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
  await row.getByLabel('Actions for Ben').click()
  await page.getByRole('button', { name: 'Delete account…' }).click()
  await expect(app.dialog.getByRole('button', { name: 'Delete account' })).toBeDisabled()
  await app.dialog.getByLabel('Type ben@example.com to confirm').fill('ben@example.com')
  await app.dialog.getByRole('button', { name: 'Delete account' }).click()
  await expect(page.getByText('Nobody matches this.')).toBeVisible()
  await other.page.context().close()
})

test('makes backups and shows how much happens', async ({ app }) => {
  const { page } = app
  await app.addTask('Counted')
  await app.open('/admin/maintenance', 'Administration')
  await page.getByRole('button', { name: 'Run Back up' }).click()
  await expect(page.getByText(/Saved backup-\d+-\d+\.db/)).toBeVisible()
  const download = page.waitForEvent('download')
  await page.getByRole('link', { name: 'Download the backup' }).click()
  expect((await download).suggestedFilename()).toMatch(/^backup-.*\.db$/)

  await page.getByRole('link', { name: 'Overview' }).click()
  await expect(page.getByText('There are no automatic backups.')).toBeVisible()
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
