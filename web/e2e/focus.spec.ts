// Where the keyboard continues after something closes, and what is easy to hit with a finger.
import { expect, test } from './app'

const setDate = (days: number) => { const date = new Date(); date.setDate(date.getDate() + days); return date.toLocaleDateString('sv') }

test('the focus returns after closing a task or adding one', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content, { due_date: setDate(0) })
  await app.open('/today', 'Today')
  const two = app.nameOf('Two')

  const open = async () => {
    await two.focus()
    await page.keyboard.press('Enter')
    await expect(app.dialog).toHaveCount(1)
  }
  await open()
  await app.dialog.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(two).toBeFocused()
  await open()
  await page.goBack()
  await expect(two).toBeFocused()

  await page.keyboard.press('q')
  await expect(app.dialog.getByLabel('Task name')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(two).toBeFocused()

  // Opening a task from the search, which is another dialog.
  await page.keyboard.press('/')
  await app.dialog.getByRole('combobox').fill('three')
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Three')
  await app.dialog.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(two).toBeFocused()

  const add = page.locator('main').getByRole('button', { name: 'Add task' })
  await add.focus()
  await page.keyboard.press('Enter')
  await expect(page.locator('main').getByLabel('Task name')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(add).toBeFocused()
})

test('the arrow keys continue where a task went away', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three', 'Four']) await app.addTask(content, { due_date: setDate(0) })
  await app.open('/today', 'Today')
  await app.nameOf('Two').focus()
  await page.keyboard.press('Enter')
  await app.dialog.getByRole('button', { name: 'Complete task' }).click()
  await expect(app.row('Two')).toHaveCount(0)
  await expect(app.dialog).toHaveCount(0)
  await page.keyboard.press('ArrowDown')
  await expect(app.nameOf('Three')).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(app.nameOf('Four')).toBeFocused()
})

test('search shows tasks before settings that mention the word', async ({ app }) => {
  const { page } = app
  await app.addTask('Choose the theme of the party')
  await app.open('/today', 'Today')
  await page.keyboard.press('/')
  await app.dialog.getByRole('combobox').fill('the')
  const options = page.getByRole('option')
  await expect(options.first()).toContainText('Choose the theme')
  await expect(options.filter({ hasText: 'Settings' }).first()).toBeVisible()
})

test('says which page is open, and what the details of a task are', async ({ app }) => {
  const { page } = app
  await app.addTask('One', { due_date: setDate(0) })
  await app.open('/today', 'Today')
  await expect(page.locator('aside [aria-current=page]')).toHaveText(/Today/)
  await app.nameOf('One').click()
  await expect(app.dialog.getByRole('button', { name: 'Priority: None' })).toBeVisible()
  await expect(app.dialog.getByRole('button', { name: 'Project: Inbox' })).toBeVisible()
})

test('fits fingers on a phone', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const { newPerson } = await import('./app')
  const app = await newPerson(browser, server.url, { viewport: { width: 360, height: 780 }, hasTouch: true, isMobile: true })
  const { page } = app
  await app.signUp()
  await app.addTask('One', { due_date: setDate(0) })
  await page.reload()
  await app.nameOf('One').tap()
  // The keyboard of a phone would cover the calendar.
  await app.dialog.getByRole('button', { name: /^Date/ }).tap()
  await expect(page.getByLabel('Type a date')).toBeVisible()
  await expect(page.getByLabel('Type a date')).not.toBeFocused()
  await page.keyboard.press('Escape')
  await app.dialog.getByLabel('Task actions').tap()
  await page.getByRole('button', { name: 'Select', exact: true }).tap()

  const bar = page.getByRole('toolbar')
  await expect(bar).toBeVisible()
  // Also with a wider font than on this computer.
  await page.addStyleTag({ content: '[role=toolbar] strong { letter-spacing: 1.5px }' })
  const { x, width } = (await bar.boundingBox())!
  expect(x).toBeGreaterThanOrEqual(0)
  expect(x + width).toBeLessThanOrEqual(360)
  for (const button of await bar.getByRole('button').all()) {
    const box = (await button.boundingBox())!
    expect(box.height).toBeGreaterThanOrEqual(40)
    expect(box.width).toBeGreaterThanOrEqual(34)
  }
  await page.context().close()
})
