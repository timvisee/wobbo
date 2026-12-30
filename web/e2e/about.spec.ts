import { expect, test } from './app'

test('tells what this is, and links to the source code', async ({ app }) => {
  const { page } = app
  await page.goto(app.url + '/settings')
  await page.getByRole('link', { name: 'About', exact: true }).click()
  await expect(page.getByText(/^Version \d+\.\d+\.\d+$/)).toBeVisible()
  const link = page.getByRole('link', { name: 'Wobbo on GitHub' })
  await expect(link).toHaveAttribute('href', 'https://github.com/timvisee/wobbo')
  await expect(link).toHaveAttribute('target', '_blank')
})

test('shows the mascot in a mood that fits', async ({ app }) => {
  const { page } = app
  const mascot = (mood: string) => page.locator(`main .mascot.${mood}`)
  await app.open('/settings/about', 'Settings')
  await expect(page.getByRole('region', { name: 'Meet Wobbo' }).locator('.mascot')).toHaveCount(6)
  await app.open('/nope', 'Not found')
  await expect(mascot('puzzled')).toBeVisible()
  await app.addTask('Milk', { due_date: await app.page.evaluate(() => new Date().toLocaleDateString('sv')) })
  await app.open('/today', 'Today')
  await expect(app.row('Milk')).toBeVisible()
  await page.getByRole('button', { name: 'Hide these steps' }).click()
  await expect(page.locator('main .mascot')).toHaveCount(0)
  await page.getByLabel('Complete Milk').click()
  await expect(mascot('happy')).toBeVisible()
})
