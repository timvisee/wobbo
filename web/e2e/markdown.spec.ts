import { expect, test } from './app'

test('shows Markdown in descriptions and comments', async ({ app }) => {
  const { dialog } = app
  const { id } = await app.addTask('Trip', { description: '## **Big** plans\n\n- [ ] book *train*\n\n> quiet car\n\n```\na **b**\n```\n[site](https://example.com/a)' })
  await app.api('POST', `/tasks/${id}/comments`, { content: 'Use `rail` **now** <b>x</b>' })
  await app.open('/inbox', 'Inbox')
  // Only the words in a list.
  await expect(app.row('Trip')).toContainText('Big plans')
  await expect(app.row('Trip')).not.toContainText('*')
  await app.nameOf('Trip').click()
  await expect(dialog.getByRole('heading', { name: 'Big plans' }).locator('strong')).toHaveText('Big')
  await expect(dialog.locator('em')).toHaveText('train')
  await expect(dialog.locator('.code')).toHaveText('a **b**')
  await expect(dialog.getByRole('link', { name: 'site' })).toHaveAttribute('href', 'https://example.com/a')
  await expect(dialog.locator('.comment code')).toHaveText('rail')
  await expect(dialog.locator('.comment')).toContainText('now <b>x</b>')
  await dialog.getByRole('checkbox', { name: 'book train' }).click()
  await app.savedTask('Trip').toMatchObject({ description: expect.stringContaining('- [x] book *train*') })
  // It's changed as it was typed.
  await dialog.locator('.description').click({ position: { x: 300, y: 5 } })
  await expect(dialog.getByRole('textbox', { name: 'Description' })).toHaveValue(/^## \*\*Big\*\* plans/)
})

test('a description with only links can be changed', async ({ app }) => {
  const { dialog } = app
  const { id } = await app.addTask('Read', { description: 'https://example.com/a' })
  await app.addTask('Plain', { description: 'No links' })
  await app.open(`/inbox?task=${id}`, 'Inbox')
  await expect(dialog.getByRole('link', { name: 'https://example.com/a' })).toBeVisible()
  await app.page.screenshot({ path: 'test-results/links.png' })
  await dialog.getByRole('button', { name: 'Edit description' }).click()
  const field = dialog.getByRole('textbox', { name: 'Description' })
  await expect(field).toBeFocused()
  await app.page.keyboard.type(' and b')
  await field.blur()
  await app.savedTask('Read').toMatchObject({ description: 'https://example.com/a and b' })
  await app.page.keyboard.press('Escape')
  await app.closed()
  await app.nameOf('Plain').click()
  await expect(dialog.getByText('No links')).toBeVisible()
  // Only for the keyboard, as a click on the text does the same.
  await expect(dialog.getByRole('button', { name: 'Edit description' })).toHaveCSS('opacity', '0')
  await dialog.getByText('No links').click()
  await expect(field).toBeFocused()
})

test('dialogs have the tint of the project', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.api('PUT', `/projects/${id}/look`, { look: { tint: 'pink' } })
  await app.addTask('Weeds', { project_id: id })
  await app.open(`/project/${id}`, 'Garden')
  await app.nameOf('Weeds').click()
  await expect(dialog).toHaveAttribute('data-tint', 'pink')
  await page.keyboard.press('Escape')
  await app.closed()
  await page.keyboard.press('q')
  await expect(dialog).toHaveAttribute('data-tint', 'pink')
  // Along with where it goes.
  await dialog.getByRole('button', { name: /^Project: / }).click()
  await dialog.getByRole('button', { name: 'Inbox' }).last().click()
  await expect(dialog).not.toHaveAttribute('data-tint')
})

test('keys and pasting make Markdown', async ({ app }) => {
  const { page } = app
  await app.addTask('Pack')
  await app.open('/inbox', 'Inbox')
  await app.row('Pack').click()
  const field = page.getByRole('textbox', { name: 'Description', exact: true })
  await field.fill('Bring the tent')
  await field.press('ControlOrMeta+Shift+ArrowLeft')
  await field.press('ControlOrMeta+b')
  await expect(field).toHaveValue('Bring the **tent**')
  await field.press('ControlOrMeta+b')
  await expect(field).toHaveValue('Bring the tent')
  await field.evaluate((element) => {
    const data = new DataTransfer()
    data.setData('text/plain', 'https://example.com/tent')
    // Firefox keeps what is in an event that isn't from the browser to itself.
    element.dispatchEvent(Object.defineProperty(new ClipboardEvent('paste', { bubbles: true, cancelable: true }), 'clipboardData', { value: data }))
  })
  await expect(field).toHaveValue('Bring the [tent](https://example.com/tent)')
  await field.press('ControlOrMeta+z')
  await expect(field).toHaveValue('Bring the tent')
})
