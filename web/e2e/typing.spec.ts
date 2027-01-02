// What someone is typing isn't lost, whatever happens to the page meanwhile.
import { day, expect, test } from './app'

test('offers to continue with a task after going to another page', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.keyboard.type('Half a ta')
  await page.locator('aside').getByRole('link', { name: 'Today' }).click()
  await expect(page.getByText('That task wasn’t added')).toBeVisible()
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.keyboard.type('sk')
  await page.keyboard.press('Enter')
  await app.savedTask('Half a task').not.toBeNull()
})

test('offers to continue with a task for a day in Upcoming', async ({ app }) => {
  const { page } = app
  await app.open('/upcoming', 'Upcoming')
  await page.getByRole('button', { name: /^Add task on/ }).nth(2).click()
  await page.keyboard.type('For that day')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(page.getByRole('dialog', { name: 'Add task' })).toBeVisible()
  await page.keyboard.press('Enter')
  await app.savedTask('For that day').toMatchObject({ due_date: await day(app, 2) })
})

test('offers to continue with a task after loading the page again', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  await page.keyboard.type('Survives this')
  await page.reload()
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.keyboard.press('Enter')
  await app.savedTask('Survives this').not.toBeNull()
  await page.reload()
  await expect(app.page.getByRole('heading', { name: 'Inbox', exact: true })).toBeVisible()
  await expect(page.getByText('That task wasn’t added')).toHaveCount(0)
})

test('saves a name and description that are being typed when the page is loaded again', async ({ app }) => {
  const { page } = app
  page.on('dialog', (dialog) => void dialog.accept())
  await app.addTask('Old name')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Old name').click()
  await page.getByRole('dialog').getByLabel('Task name').fill('New name')
  await page.reload()
  await app.savedTask('New name').not.toBeNull()
})

test('saves a name that is being typed when someone else completes the task', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Shared one')
  // A task that is completed before everything is loaded is shown as completed instead.
  const loaded = page.waitForResponse(/\/api\/state/)
  await app.open('/inbox', 'Inbox')
  await (await loaded).finished()
  await app.nameOf('Shared one').click()
  await page.getByRole('dialog').getByLabel('Task name').fill('Shared one and more')
  await app.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect.poll(async () => (await app.api('GET', '/tasks/completed')).map((task: { content: string }) => task.content)).toEqual(['Shared one and more'])
})

test('says so when a task is deleted while its name is typed', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Shared one')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Shared one').click()
  await page.getByRole('dialog').getByLabel('Task name').fill('Shared one and more')
  await app.api('DELETE', `/tasks/${id}`)
  await expect(page.getByText(/Couldn’t save “Shared one/)).toBeVisible()
})

test('holding a key down completes only one task', async ({ app }) => {
  const { page } = app
  for (const name of ['One', 'Two', 'Three']) await app.addTask(name)
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Three')).toBeVisible()
  await page.keyboard.press('j')
  // Without letting go, which repeats it.
  await page.keyboard.down('e')
  await page.keyboard.down('e')
  await page.keyboard.down('e')
  await page.keyboard.up('e')
  await app.saved((state) => state.tasks.filter((task) => task.completed_at === null).length).toBe(2)
  await page.waitForTimeout(500)
  await app.saved((state) => state.tasks.filter((task) => task.completed_at === null).length).toBe(2)
})

test('picks a time on a page that is sorted by it', async ({ app }) => {
  const { page } = app
  const due_date = await day(app, 0)
  await app.addTask('Early', { due_date, due_time: '08:00' })
  await app.addTask('Moves', { due_date, due_time: '07:00' })
  await app.open('/today', 'Today')
  await app.row('Moves').hover()
  await app.row('Moves').getByRole('button', { name: 'Date' }).click()
  const time = page.locator('[popover]:popover-open input[type=time]')
  await time.fill('09:30')
  await expect(time).toBeVisible()
  await time.fill('14:30')
  await page.keyboard.press('Escape')
  await app.savedTask('Moves').toMatchObject({ due_time: '14:30' })
})

test('moves a subtask past a completed one that is hidden', async ({ app }) => {
  const { page } = app
  const parent = await app.addTask('Parent')
  await app.addTask('First', { parent_id: parent.id })
  const hidden = await app.addTask('Hidden', { parent_id: parent.id })
  await app.addTask('Last', { parent_id: parent.id })
  await app.api('POST', `/tasks/${hidden.id}/complete`, { today: await day(app, 0) })
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Parent')).toBeVisible()
  const children = page.locator('main .children')
  await children.locator('[data-task]', { hasText: 'Last' }).locator('[data-open]').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect(children.locator('[data-task]').first()).toContainText('Last')
})

test('dragging one of several selected tasks to another day moves all of them', async ({ app }) => {
  const { page } = app
  const due_date = await day(app, 1)
  for (const name of ['One', 'Two', 'Three']) await app.addTask(name, { due_date })
  await app.open('/upcoming', 'Upcoming')
  await app.row('One').focus()
  await app.nameOf('One').click({ modifiers: ['ControlOrMeta'] })
  await app.nameOf('Two').click({ modifiers: ['ControlOrMeta'] })
  await app.drag(app.nameOf('One'), page.getByRole('heading', { name: /^Today/ }), { x: 40, y: 38 })
  const today = await day(app, 0)
  await app.savedTask('One').toMatchObject({ due_date: today })
  await app.savedTask('Two').toMatchObject({ due_date: today })
  await app.savedTask('Three').toMatchObject({ due_date })
})

test('offers a task again when the page is loaded once more, and keeps a comment that is being changed', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.keyboard.type('Survives twice')
  await page.reload()
  await expect(page.getByText('That task wasn’t added')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.keyboard.press('Enter')
  await app.savedTask('Survives twice').not.toBeNull()

  const { id } = (await app.task('Survives twice'))!
  await app.api('POST', `/tasks/${id}/comments`, { content: 'First' })
  await page.goto(`${app.url}/inbox?task=${id}`)
  await page.getByRole('button', { name: 'Edit comment' }).click()
  await page.getByLabel('Edit comment').fill('First and more')
  await page.reload()
  await expect.poll(async () => JSON.stringify(await app.api('GET', `/tasks/${id}/comments`))).toContain('First and more')
})

test('a half-typed task and a picked date survive the end of the session', async ({ app }) => {
  const { page } = app
  await app.addTask('Move me', { due_date: await day(app, 0) })
  await app.open('/today', 'Today')
  await app.row('Move me').hover()
  await app.row('Move me').getByRole('button', { name: 'Date', exact: true }).click()
  await page.getByLabel('Time').fill('09:30')
  await page.context().clearCookies()
  await page.evaluate(() => window.dispatchEvent(new Event('online')))
  // The next change finds out.
  await page.keyboard.press('Escape')
  await app.signIn()
  await app.savedTask('Move me').toMatchObject({ due_time: '09:30' })
  // Nothing keeps it from getting the latest after that.
  await app.addTask('Added elsewhere', { due_date: await day(app, 0) })
  await expect(app.row('Added elsewhere')).toBeVisible()

  await page.keyboard.press('q')
  await page.keyboard.type('Half a task')
  await page.context().clearCookies()
  await page.evaluate(() => window.dispatchEvent(new Event('online')))
  await app.signIn()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Half a task')
  await page.keyboard.press('Enter')
  await app.savedTask('Half a task').not.toBeNull()
})

test('continues with a task while the form for another is open', async ({ app }) => {
  const { page, dialog } = app
  await app.open('/inbox', 'Inbox')
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.keyboard.type('The first')
  await page.locator('aside').getByRole('link', { name: 'Today' }).click()
  await expect(page.getByText('That task wasn’t added')).toBeVisible()
  await page.keyboard.press('q')
  await page.keyboard.type('The second')
  await expect(page.getByRole('button', { name: 'Continue' })).toHaveCount(1)
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('The first')
  // That one is offered in turn.
  await expect(page.getByRole('button', { name: 'Continue' })).toHaveCount(1)
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('The second')
})
