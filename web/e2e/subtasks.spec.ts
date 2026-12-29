import { expect, test } from './app'

test('subtasks go five levels deep, with actions for all of them', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('Trip')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Trip').click()
  await expect(dialog.getByRole('heading', { name: /Subtasks/ })).toHaveCount(0)
  for (const name of ['L1', 'L2', 'L3', 'L4', 'L5']) {
    await dialog.getByRole('button', { name: 'Add subtask' }).click()
    await dialog.locator('.editor').getByLabel('Task name').fill(name)
    await page.keyboard.press('Enter')
    await expect(dialog.locator('.list').getByText(name)).toBeVisible()
    await page.keyboard.press('Escape')
    await dialog.locator('.list').getByText(name).click()
    await expect(dialog.getByLabel('Task name')).toHaveValue(name)
  }
  await expect(dialog.getByRole('button', { name: 'Add subtask' })).toHaveCount(0)

  await dialog.getByRole('navigation', { name: 'Part of' }).getByRole('button', { name: 'L2' }).click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('L2')
  const action = async (name: string) => {
    await page.waitForTimeout(300) // A menu that just closed ignores clicks.
    await dialog.getByLabel('Task actions').click()
    await dialog.getByRole('button', { name }).click()
  }
  await action('Duplicate')
  await app.saved((state) => state.tasks.length).toBe(10)
  await action('Make a task of its own')
  await app.saved((state) => state.tasks.filter((task) => task.content === 'L2' && !task.parent_id).length).toBe(1)
  await action('Delete task')
  await app.saved((state) => state.tasks.length).toBe(6)
  await app.undo()
  await app.saved((state) => state.tasks.length).toBe(10)
})

test('subtasks count, and completing one can be undone', async ({ app }) => {
  const { dialog } = app
  const parent = await app.addTask('Pack books')
  for (const content of ['Buy boxes', 'Sort shelves']) await app.addTask(content, { parent_id: parent.id })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Pack books').click()
  await dialog.getByLabel('Complete Buy boxes').click()
  await expect(dialog.getByText('1/2')).toBeVisible()
  await app.undo()
  await expect(dialog.getByText('0/2')).toBeVisible()
})

test('the form for a subtask stands apart from the task around it', async ({ app }) => {
  await app.addTask('Plan a trip')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Plan a trip').click()
  await app.dialog.getByRole('button', { name: 'Add subtask' }).click()
  const form = app.dialog.locator('form').filter({ has: app.page.getByLabel('Task name') }).last()
  await expect(form).toHaveCSS('border-top-width', '1px')
  const [inside, outside] = await Promise.all([form, app.dialog].map((part) => part.evaluate((element) => getComputedStyle(element).backgroundColor)))
  expect(inside).not.toBe(outside)
  await app.dialog.screenshot({ path: process.env.SHOT ?? 'test-results/subtask.png' })
})
