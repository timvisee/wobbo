// The keyboard goes on where it was, whatever goes away.
import { expect, test } from './app'

test.skip(({ isMobile }) => isMobile, 'without a keyboard')

const focused = '[data-task]:has(:focus)'

test('after undo, deleting from the details, and hiding the sidebar', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  await page.goto(`${app.url}/inbox`)
  const row = (name: string) => page.locator('main [data-task]', { hasText: name })
  await row('Two').locator('[data-open]').focus()
  await page.keyboard.press('Delete')
  await expect(row('Two')).toHaveCount(0)
  await page.getByRole('button', { name: 'Undo' }).focus()
  await page.keyboard.press('Enter')
  await expect(row('Two')).toBeVisible()
  await expect(page.locator(`main ${focused}`)).toHaveCount(1)

  await row('Two').locator('[data-open]').focus()
  await page.keyboard.press('Enter')
  await page.getByRole('dialog').getByRole('button', { name: 'Task actions' }).focus()
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'Delete task' }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.locator(`main ${focused}`)).toContainText('Three')

  await page.getByRole('button', { name: 'Hide sidebar' }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: 'Show sidebar' })).toBeFocused()
})

test('links in a description can be reached', async ({ app }) => {
  const { page } = app
  await app.addTask('Trip', { description: 'See https://example.com/a\n- [ ] Tent' })
  await page.goto(`${app.url}/inbox`)
  await page.locator('main [data-task] [data-open]').first().focus()
  await page.keyboard.press('Enter')
  const link = page.getByRole('dialog').getByRole('link', { name: /example/ })
  await link.focus()
  await expect(link).toBeFocused()
  await page.getByRole('dialog').getByRole('button', { name: 'Edit description' }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('dialog').locator('textarea.description')).toBeFocused()
})

test('undo with a key works a bit longer than its message', async ({ app }) => {
  const { page } = app
  await app.addTask('One')
  await page.goto(`${app.url}/inbox`)
  await page.locator('main [data-open]').first().focus()
  await page.keyboard.press('1')
  await page.keyboard.press('Delete')
  await expect(page.getByRole('button', { name: 'Undo' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Undo' })).toHaveCount(0, { timeout: 15_000 })
  await page.keyboard.press('z')
  await expect(page.locator('main [data-task]')).toHaveCount(1)
})

test('undo with a key leaves older changes alone', async ({ app }) => {
  const { page } = app
  await app.addTask('One')
  await app.addTask('Two')
  await page.goto(`${app.url}/inbox`)
  const rows = page.locator('main [data-task]')
  await rows.filter({ hasText: 'One' }).locator('[data-open]').focus()
  await page.keyboard.press('Delete')
  await expect(rows).toHaveCount(1)
  await expect(page.getByRole('button', { name: 'Undo' })).toHaveCount(0, { timeout: 15_000 })
  await rows.locator('[data-open]').focus()
  await page.keyboard.press('1')
  await app.savedTask('Two').toMatchObject({ priority: 1 })
  await page.keyboard.press('z')
  await page.waitForTimeout(300)
  await expect(rows).toHaveCount(1)
})
