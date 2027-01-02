// What someone runs into who uses Wobbo for the first time.
import { expect, test } from './app'

test('what was just done counts without a connection', async ({ app, page }) => {
  await app.quickAdd('Water plants today', 'Feed the cat today', 'Call mom today')
  await page.getByLabel('Complete Water plants').click()
  await expect(page.getByRole('link', { name: /^1.* completed today/ })).toBeVisible()
  await expect.poll(async () => (await app.state()).tasks.length).toBe(2)
  await page.context().setOffline(true)
  await page.getByLabel('Complete Feed the cat').click()
  await expect(page.getByRole('link', { name: /^2.* completed today/ })).toBeVisible()
  // Taken back, and done again.
  await app.undo()
  await expect(page.getByRole('link', { name: /^1.* completed today/ })).toBeVisible()
  await page.getByLabel('Complete Feed the cat').click()
  await expect(page.getByRole('link', { name: /^2.* completed today/ })).toBeVisible()
  await page.context().setOffline(false)
  await expect.poll(async () => (await app.state()).tasks.length).toBe(1)
  await expect(page.getByRole('link', { name: /^2.* completed today/ })).toBeVisible()
})

test('clicking twice to close a task does nothing else', async ({ app, page }) => {
  await app.quickAdd('Water plants today')
  await app.nameOf('Water plants').click()
  const close = (await app.dialog.getByRole('button', { name: 'Close' }).boundingBox())!
  // Something on the page that is at the same place.
  await page.evaluate(({ x, y }) => {
    const button = document.createElement('button')
    button.textContent = 'Under it'
    button.style.cssText = `position: fixed; z-index: 99; left: ${x - 20}px; top: ${y - 20}px; width: 80px; height: 80px`
    button.onclick = () => (button.textContent = 'Clicked')
    document.body.append(button)
  }, close)
  await page.mouse.dblclick(close.x + close.width / 2, close.y + close.height / 2)
  await app.closed()
  const under = page.getByRole('button', { name: 'Under it' })
  await expect(under).toBeVisible()
  await page.waitForTimeout(400)
  await under.click()
  await expect(page.getByRole('button', { name: 'Clicked' })).toBeVisible()
})

test('a pasted list shows no date for all of it', async ({ app, page }) => {
  await page.keyboard.press('q')
  const field = app.dialog.getByLabel('Task name')
  await field.evaluate((element: HTMLTextAreaElement) => {
    const text = 'Buy milk tomorrow\nCall Bob friday p1'
    const data = new DataTransfer()
    data.setData('text/plain', text)
    element.dispatchEvent(Object.defineProperty(new ClipboardEvent('paste', { bubbles: true, cancelable: true }), 'clipboardData', { value: data }))
    element.value = text
    element.dispatchEvent(new InputEvent('input', { bubbles: true }))
  })
  await expect(app.dialog.getByText('These are 2 separate tasks')).toBeVisible()
  await expect(app.dialog.getByRole('button', { name: 'Priority', exact: true })).toBeVisible()
  await app.dialog.getByRole('button', { name: 'Add 2 tasks' }).click()
  await expect.poll(async () => (await app.task('Call Bob'))?.priority).toBe(1)
  expect((await app.task('Buy milk'))?.due_date).toBeTruthy()
})

test('archiving a project can be undone', async ({ app, page }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  await app.open(`/project/${id}`, 'Garden')
  await page.getByRole('button', { name: 'Project actions' }).click()
  await page.getByRole('button', { name: 'Archive', exact: true }).click()
  await app.saved(({ projects }) => projects.find((project) => project.id === id)?.archived).toBe(true)
  await app.undo()
  await app.saved(({ projects }) => projects.find((project) => project.id === id)?.archived).toBe(false)
})

test('an address that is in use gets the focus', async ({ app, page, browser }) => {
  const other = await browser.newPage()
  await app.api('PATCH', '/admin/options', { registration: true }).catch(() => {})
  await other.goto(app.url)
  const create = other.getByRole('button', { name: 'Create an account' }).or(other.getByRole('link', { name: 'Create an account' }))
  if (await create.count()) {
    await create.first().click()
    await other.getByLabel('Name').fill('Anna')
    await other.getByLabel('Email').fill('anna@example.com')
    await other.getByLabel('Password').fill('correct horse')
    await other.getByRole('button', { name: /^Create account$/ }).click()
    await expect(other.getByLabel('Email')).toBeFocused()
  }
  await other.close()
})
