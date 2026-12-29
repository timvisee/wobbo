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
