import { day, expect, test, type App } from './app'

const selected = (app: App) => expect.poll(async () => (await app.page.locator('main .task.selected .content').allTextContents()).join())
const withPriority = (app: App, priority: number) => app.saved((state) => state.tasks.filter((task) => task.priority === priority).map((task) => task.content).sort().join())
const pick = (app: App, name: string, ...modifiers: ('ControlOrMeta' | 'Shift')[]) => app.nameOf(name).click({ modifiers })

test.beforeEach(async ({ app }) => {
  const today = await day(app, 0)
  await app.addTask('T1', { due_date: today, due_time: '09:00' })
  await app.addTask('T2', { due_date: today, recurrence: 'FREQ=DAILY' })
  await app.addTask('T3', { labels: ['x'] })
  const parent = await app.addTask('T4')
  await app.addTask('Sub', { parent_id: parent.id })
  await app.addTask('T5')
  await app.api('POST', '/projects', { name: 'Work', color: 'blue', layout: 'list' })
  await app.open('/inbox', 'Inbox')
  await expect(app.row('T5')).toBeVisible()
})

test('clicks with modifiers select tasks and ranges', async ({ app }) => {
  await pick(app, 'T1', 'ControlOrMeta')
  await pick(app, 'T3', 'ControlOrMeta')
  await selected(app).toBe('T1,T3')
  await expect(app.dialog).toHaveCount(0)
  await pick(app, 'T5', 'Shift')
  await selected(app).toBe('T3,T4,Sub,T5')
  await pick(app, 'T1', 'Shift')
  await selected(app).toBe('T1,T2,T3')
  await app.page.keyboard.press('ControlOrMeta+a')
  await selected(app).toBe('T1,T2,T3,T4,Sub,T5')
  expect(await app.page.evaluate(() => getSelection()!.toString())).toBe('')
  await app.page.keyboard.press('Escape')
  await selected(app).toBe('')
})

test('the keyboard selects too, and changes apply to all of them at once', async ({ app }) => {
  const { page } = app
  await pick(app, 'T1', 'ControlOrMeta')
  await page.keyboard.press('Shift+ArrowDown')
  await page.keyboard.press('Shift+ArrowDown')
  await page.keyboard.press('Shift+ArrowUp')
  await selected(app).toBe('T1,T2')
  await page.keyboard.press('2')
  await withPriority(app, 2).toBe('T1,T2')
  await app.undo()
  await withPriority(app, 2).toBe('')
  // A new date keeps times and repeats.
  await page.keyboard.press('d')
  await page.locator('[popover] .shortcuts').getByText('Tomorrow').click()
  const tomorrow = await day(app, 1)
  await app.savedTask('T1').toMatchObject({ due_date: tomorrow, due_time: '09:00' })
  await app.savedTask('T2').toMatchObject({ due_date: tomorrow, recurrence: 'FREQ=DAILY' })
})

test('the bar labels, moves, deletes and completes', async ({ app }) => {
  const { page } = app
  const bar = page.getByRole('toolbar')
  await pick(app, 'T3', 'ControlOrMeta')
  await pick(app, 'T5', 'ControlOrMeta')
  await bar.getByLabel('Labels').click()
  await page.getByLabel('Find or create a label').fill('new')
  await page.keyboard.press('Enter')
  await app.savedTask('T3').toMatchObject({ labels: ['new', 'x'] })
  await app.savedTask('T5').toMatchObject({ labels: ['new'] })
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')

  await pick(app, 'T4', 'ControlOrMeta')
  await bar.getByLabel('Move to').click()
  await page.locator('[popover]').getByRole('button', { name: 'Work' }).click()
  const work = (await app.state()).projects.find((project) => project.name === 'Work')!.id
  await app.savedTask('Sub').toMatchObject({ project_id: work, parent_id: expect.any(String) })

  await pick(app, 'T1', 'ControlOrMeta')
  await pick(app, 'T5', 'Shift')
  await page.keyboard.press('Delete')
  await app.saved((state) => state.tasks.length).toBe(2)
  await app.undo()
  await app.saved((state) => state.tasks.length).toBe(6)
  await expect(app.row('T5')).toBeVisible()
  await pick(app, 'T1', 'ControlOrMeta')
  await pick(app, 'T5', 'Shift')
  await bar.getByLabel('Complete').click()
  await expect(page.getByText('4 tasks completed')).toBeVisible()
  await app.savedTask('T5').toBeNull()
  await app.undo()
  await app.savedTask('T5').not.toBeNull()
  await app.savedTask('T2').toMatchObject({ due_date: await day(app, 0) })
})

test('right click changes the whole selection', async ({ app }) => {
  await pick(app, 'T3', 'ControlOrMeta')
  await pick(app, 'T5', 'ControlOrMeta')
  await app.nameOf('T3').click({ button: 'right' })
  await expect(app.page.getByText('2 selected tasks')).toBeVisible()
  await app.page.getByRole('button', { name: 'Priority Urgent' }).click()
  await withPriority(app, 1).toBe('T3,T5')
})

test.describe('completed tasks', () => {
  const rows = (app: App) => app.page.locator('main [data-completed]')
  const chosen = (app: App) => expect.poll(() => app.page.locator('main [data-completed].selected').count())
  const row = (app: App, name: string) => rows(app).filter({ hasText: name })
  const inTrash = (app: App) => expect.poll(async () => (await app.api('GET', '/trash')).length)

  test.beforeEach(async ({ app }) => {
    const today = await day(app, 0)
    // The last one is at the top.
    for (const name of ['D5', 'D4', 'D3', 'D2', 'D1']) {
      const { id } = await app.addTask(name)
      await app.api('POST', `/tasks/${id}/complete`, { today })
    }
    await app.open('/completed', 'Completed')
    await expect(rows(app)).toHaveCount(5)
  })

  test('are selected with modifiers, and deleted at once', async ({ app }) => {
    const { page } = app
    const bar = page.getByRole('toolbar')
    await row(app, 'D1').click({ modifiers: ['ControlOrMeta'] })
    await expect(app.dialog).toHaveCount(0)
    await row(app, 'D4').click({ modifiers: ['Shift'] })
    await chosen(app).toBe(4)
    await row(app, 'D2').click({ modifiers: ['ControlOrMeta'] })
    await expect(bar).toContainText('3 selected')
    await bar.getByRole('button', { name: 'Delete' }).click()
    await expect(rows(app)).toHaveCount(2)
    await expect(bar).toHaveCount(0)
    await inTrash(app).toBe(3)
    await app.undo()
    await expect(rows(app)).toHaveCount(5)
    await inTrash(app).toBe(0)
  })

  test('are selected with the keyboard', async ({ app }) => {
    const { page } = app
    await page.keyboard.press('ArrowDown')
    await expect(row(app, 'D1').locator('[data-open]')).toBeFocused()
    await page.keyboard.press('s')
    await page.keyboard.press('Shift+ArrowDown')
    await chosen(app).toBe(2)
    await page.keyboard.press('Escape')
    await chosen(app).toBe(0)
    await page.keyboard.press('Shift+ArrowDown')
    await chosen(app).toBe(2)
    await page.keyboard.press('Delete')
    await expect(rows(app)).toHaveCount(3)
    await expect(row(app, 'D4').locator('[data-open]')).toBeFocused()
    await inTrash(app).toBe(2)
  })

  test('are selected without a key, after choosing to', async ({ app }) => {
    const { page } = app
    const bar = page.getByRole('toolbar')
    await page.getByRole('button', { name: 'Select', exact: true }).click()
    await expect(bar.getByRole('button', { name: 'Delete' })).toBeDisabled()
    await page.getByRole('button', { name: 'Select D2' }).click()
    await page.getByRole('button', { name: 'D5' }).last().click()
    await expect(app.dialog).toHaveCount(0)
    await expect(bar).toContainText('2 selected')
    // Never delete what can't be seen.
    await page.getByLabel('Find a completed task').fill('D1')
    await expect(bar).toHaveCount(0)
    await expect(rows(app)).toHaveCount(1)
    // From an open one, such as on a phone.
    await row(app, 'D1').click()
    await app.dialog.getByRole('button', { name: 'Select' }).click()
    await expect(bar).toContainText('1 selected')
    await bar.getByLabel('Clear selection').click()
    await expect(page.getByRole('button', { name: 'Reopen D1' })).toBeVisible()
  })

  test('are selected apart from open ones', async ({ app }) => {
    const { page } = app
    await app.open('/inbox', 'Inbox')
    await page.getByRole('button', { name: 'View' }).click()
    await page.getByLabel(/completed/i).first().click()
    await page.keyboard.press('Escape')
    await expect(rows(app)).toHaveCount(5)
    await pick(app, 'T1', 'ControlOrMeta')
    await selected(app).toBe('T1')
    await row(app, 'D1').click({ modifiers: ['ControlOrMeta'] })
    await selected(app).toBe('')
    await chosen(app).toBe(1)
    await pick(app, 'T3', 'ControlOrMeta')
    await chosen(app).toBe(0)
    await selected(app).toBe('T3')
  })
})
