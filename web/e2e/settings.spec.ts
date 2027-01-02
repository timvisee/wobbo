import { buffer } from 'node:stream/consumers'
import { day, expect, test } from './app'

test('settings are saved and apply', async ({ app }) => {
  const { page } = app
  await app.addTask('Later today', { due_date: await day(app, 0) })
  await app.open('/settings', 'Settings')
  await page.getByRole('radio', { name: 'Violet' }).check({ force: true })
  await page.getByLabel('First day of the week').selectOption('6')
  await page.getByLabel('Time format').selectOption('24')
  await page.getByLabel('Start page').selectOption('upcoming')
  await page.getByLabel(/Daily goal/).fill('2')
  await page.keyboard.press('Tab')
  await app.saved((state) => state.user.settings).toMatchObject({ accent: 'violet', week_start: 6, time_format: '24', home: 'upcoming', goal: 2 })
  await app.open('/', 'Upcoming')
  await expect(page.locator('html')).toHaveAttribute('data-accent', 'violet')
  await app.row('Later today').hover()
  await app.row('Later today').getByRole('button', { name: 'Date', exact: true }).click()
  await expect(page.locator('.picker .grid > span').first()).toHaveAttribute('title', 'Sunday')
  await page.getByLabel('Time').fill('17:30')
  await page.keyboard.press('Escape')
  await expect(app.row('Later today').getByText('17:30')).toBeVisible()
})

test('counts completed tasks', async ({ app }) => {
  const { page } = app
  await app.addTask('Stretch', { due_date: await day(app, 0), recurrence: 'FREQ=DAILY' })
  await app.open('/today', 'Today')
  const total = async () => (await app.api('GET', '/stats')).total
  await page.getByLabel('Complete Stretch').click()
  await expect.poll(total).toBe(1)
  await app.undo()
  await expect.poll(total).toBe(0)
  await page.getByLabel('Complete Stretch').click()
  await expect.poll(total).toBe(1)
  await page.getByRole('link', { name: 'Statistics' }).click()
  await expect(page.getByRole('heading', { name: 'Statistics' })).toBeVisible()
  await page.getByRole('button', { name: '12 months' }).click()
  await expect(page.getByText('Completed per month')).toBeVisible()
})

test('downloads an export, and imports it again', async ({ app }) => {
  const { page } = app
  const parent = await app.addTask('Exported', { recurrence: 'FREQ=DAILY', due_date: await day(app, 0) })
  await app.addTask('Child', { parent_id: parent.id })
  await app.open('/settings/data', 'Settings')
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Download export' }).click()])
  expect(download.suggestedFilename()).toMatch(/\.json$/)
  await page.getByLabel('Files to import').setInputFiles({ name: 'export.json', mimeType: 'application/json', buffer: await buffer(await download.createReadStream()) })
  await expect(page.getByText('You already have this. There is nothing new.').first()).toBeVisible()
  await expect(page.getByRole('checkbox', { name: /Inbox/ })).not.toBeChecked()
})

test('importing a newer backup adds what is new and completes what is done', async ({ app }) => {
  const { page } = app
  const choose = async (rows: string) => {
    await page.getByLabel('Files to import').setInputFiles({ name: 'Garden.csv', mimeType: 'text/csv', buffer: Buffer.from(`Title,Status\n${rows}`) })
  }
  await app.open('/settings/data', 'Settings')
  await choose('Rake,Open\nMow,Open\nOld,Done\n')
  await page.getByRole('button', { name: 'Import 3 tasks' }).click()
  await expect(page.getByText('3 tasks imported')).toBeVisible()
  await page.getByRole('button', { name: 'Done' }).click()
  await app.savedTask('Rake').not.toBeNull()
  await choose('Rake,Open\nMow,Done\nOld,Done\nWater,Open\n')
  await expect(page.getByText(/adds 1 task that isn’t here and completes 1 task/)).toBeVisible()
  await expect(page.getByText('2 of 4 tasks')).toBeVisible()
  await page.getByRole('button', { name: 'Import 2 tasks' }).click()
  await app.saved((state) => state.tasks.filter(({ completed_at }) => !completed_at).map(({ content }) => content).sort()).toEqual(['Rake', 'Water'])
  expect((await app.state()).projects.filter(({ name }) => name === 'Garden')).toHaveLength(1)
})

test('imports lists of thousands, and stays quick', async ({ app }) => {
  const { page } = app
  const lines = Array.from({ length: 3000 }, (_, i) => `task,Bulk task ${i},,4,1,,,,,`)
  await app.open('/settings/data', 'Settings')
  await page.getByLabel('Files to import').setInputFiles({ name: 'Big.csv', mimeType: 'text/csv', buffer: Buffer.from(['TYPE,CONTENT,DESCRIPTION,PRIORITY,INDENT,AUTHOR,RESPONSIBLE,DATE,DATE_LANG,TIMEZONE', ...lines].join('\n')) })
  await page.getByRole('button', { name: 'Import 3000 tasks' }).click()
  await expect(page.getByText('3000 tasks imported')).toBeVisible({ timeout: 25_000 })
  await page.getByRole('button', { name: 'Done' }).click()
  await page.getByRole('link', { name: /^Big/ }).click()
  await expect(app.row('Bulk task 50').first()).toBeVisible({ timeout: 3_000 })
  expect(await page.locator('[data-task]').count()).toBeLessThanOrEqual(300)
  await page.getByLabel('Complete Bulk task 5', { exact: true }).click()
  await expect(page.getByLabel('Complete Bulk task 5', { exact: true })).toHaveCount(0, { timeout: 3_000 })
})

test('has a calendar link and API keys', async ({ app }) => {
  const { page, url } = app
  await app.addTask('Tea time', { due_date: await day(app, 0), due_time: '15:00' })
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'Create link' }).click()
  const link = page.locator('.address input')
  await expect(link).toHaveValue(/calendar/)
  const address = await link.inputValue()
  expect(await (await fetch(address)).text()).toContain('SUMMARY:Tea time')
  await page.getByRole('button', { name: 'Remove link' }).click()
  await app.sure('Remove calendar link')
  await expect.poll(async () => (await fetch(address)).status).toBe(404)

  await app.open('/settings/api', 'Settings')
  await page.getByRole('button', { name: 'New key' }).click()
  await page.getByLabel('Name').fill('Watch')
  await page.getByRole('button', { name: 'Create key' }).click()
  await expect(page.getByLabel('API key')).not.toHaveValue('')
  const token = await page.getByLabel('API key').inputValue()
  const call = (method: string, path: string, body?: unknown) => fetch(url + '/api/v1' + path, { method, headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined })
  expect((await call('POST', '/tasks', { content: 'From the API' })).status).toBe(201)
  expect((await call('GET', '/tasks')).status, 'this key only adds').toBe(403)
  await page.reload()
  await expect(page.getByLabel('API key')).toHaveCount(0)
  await page.getByLabel('Delete Watch').click()
  await app.sure('Delete key')
  await expect.poll(async () => (await call('GET', '/key')).status).toBe(401)
})

test('reminds of tasks when it is time', async ({ app }) => {
  const { page } = app
  await app.open('/settings', 'Settings')
  await page.getByLabel('On this device').check()
  const [date, time] = await page.evaluate(() => { const at = new Date(Date.now() - 60_000); return [at.toLocaleDateString('sv'), at.toLocaleTimeString('sv').slice(0, 5)] })
  await app.addTask('Tea time', { due_date: date, due_time: time })
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await page.waitForTimeout(500)
  await page.evaluate(() => { localStorage.setItem('reminded', '2020-01-01T00:00'); localStorage.removeItem('reminded-of'); document.dispatchEvent(new Event('visibilitychange')) })
  await expect(page.getByText(/: Tea time$/)).toBeVisible()
})

test('the shortcuts can be scrolled to the end', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 1200, height: 560 })
  await page.keyboard.press('?')
  await expect(app.dialog).toBeVisible()
  await app.dialog.locator('dd').last().scrollIntoViewIfNeeded()
  await expect(app.dialog.locator('dd').last()).toBeInViewport({ ratio: 1 })
})

test('text stays readable in every color', async ({ app }) => {
  const { page } = app
  for (const colorScheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme })
    const ratios = await page.evaluate(() => ['green', 'apricot', 'blue', 'violet', 'rose', 'amber', 'slate'].flatMap((accent) => {
      document.documentElement.dataset.accent = accent
      const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!
      const light = (name: string) => {
        const element = document.body.appendChild(document.createElement('i'))
        element.style.color = `var(${name})`
        canvas.fillStyle = getComputedStyle(element).color
        element.remove()
        canvas.fillRect(0, 0, 1, 1)
        const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].map((value) => { value /= 255; return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4 })
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
      }
      const side = light('--bg-side')
      return ['--text', '--muted'].map((name) => { const [a, b] = [light(name), side].sort((a, b) => b - a); return [accent, name, (a + 0.05) / (b + 0.05)] as const })
    }))
    for (const [accent, name, ratio] of ratios) expect(ratio, `${colorScheme} ${accent} ${name}`).toBeGreaterThanOrEqual(4.5)
  }
})
