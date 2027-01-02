import type { Locator } from '@playwright/test'
import { day, expect, test } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

test('adds tasks with details from their text', async ({ app }) => {
  const { page } = app
  await app.api('POST', '/projects', { name: 'House move', color: 'teal', layout: 'list' })
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const field = app.dialog.getByLabel('Task name')
  await field.pressSequentially('Call movers tomorrow 17:00 p1 #hou')
  await expect(page.getByRole('option', { name: /House move/ })).toBeVisible()
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await expect(field).toHaveValue('')
  await field.fill('Clean kitchen every! 3 days @chores')
  await field.press('Enter')
  await app.savedTask('Clean kitchen').toMatchObject({ labels: ['chores'], recurrence: expect.stringContaining('INTERVAL=3') })
  expect(await app.task('Call movers')).toMatchObject({ due_date: await day(app, 1), due_time: '17:00', priority: 1 })
})

test('a click on a recognized word makes it plain text', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  await app.dialog.getByLabel('Task name').fill('Prepare tomorrow p1')
  const marks = app.dialog.locator('mark')
  await expect(marks).toHaveText(['tomorrow', 'p1'])
  const box = (await marks.first().boundingBox())!
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
  await expect(marks).toHaveText(['p1'])
  await page.keyboard.press('Enter')
  await app.savedTask('Prepare tomorrow').toMatchObject({ priority: 1, due_date: null })
})

test('the last word of a kind counts, and a click falls back to the one before', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const field = app.dialog.getByLabel('Task name')
  await field.fill('Prepare today friday tomorrow')
  const marks = app.dialog.locator('mark')
  await expect(marks).toHaveText(['tomorrow'])
  // The edge of a word is part of it too.
  const click = async (word: Locator, end = false) => {
    const box = (await word.boundingBox())!
    await page.mouse.click(end ? box.x + box.width - 1 : box.x + box.width / 2, box.y + box.height / 2)
  }
  await click(marks, true)
  await expect(marks).toHaveText(['friday'])
  await click(app.dialog.locator('.shown span', { hasText: 'tomorrow' }))
  await expect(marks).toHaveText(['tomorrow'])
  await click(marks)
  await click(marks)
  await expect(marks).toHaveText(['today'])
  // Typing on doesn't bring those back, but the same word can be used again.
  await field.press('Home')
  await page.keyboard.type('Now ')
  await expect(marks).toHaveText(['today'])
  await field.press('End')
  await page.keyboard.type(' tomorrow')
  await expect(marks).toHaveText(['tomorrow'])
  await field.press('Enter')
  await app.savedTask('Now Prepare today friday tomorrow').toMatchObject({ due_date: await day(app, 1) })
})

test('words stay aligned with the text field', async ({ app }) => {
  await app.page.keyboard.press('q')
  await app.dialog.getByLabel('Task name').fill('A rather long name that needs more than one line, tomorrow at 9:00 p1 @somewhere and some more text to be sure')
  expect(await app.page.evaluate(() => {
    const [field, shown] = ['.name textarea', '.name .shown'].map((query) => document.querySelector('dialog ' + query)!)
    const a = getComputedStyle(field), b = getComputedStyle(shown)
    return (['fontSize', 'fontFamily', 'fontWeight', 'letterSpacing', 'wordSpacing', 'lineHeight'] as const).filter((key) => a[key] !== b[key])
      .concat(Math.abs(field.getBoundingClientRect().width - shown.getBoundingClientRect().width) > 1 ? ['width' as never] : [])
  })).toEqual([])
})

test('a pasted list becomes separate tasks', async ({ app }) => {
  await app.page.keyboard.press('q')
  // By way of another field, as that needs no permission.
  const description = app.dialog.getByLabel('Description')
  await description.fill('- [ ] Alpha tomorrow\n- Beta p2\n3. Gamma')
  await description.press('ControlOrMeta+a')
  await description.press('ControlOrMeta+x')
  await app.dialog.getByLabel('Task name').press('ControlOrMeta+v')
  await app.dialog.getByRole('button', { name: 'Add 3 tasks' }).click()
  await app.saved((state) => state.tasks.length).toBe(3)
  expect(await app.task('Beta')).toMatchObject({ priority: 2 })
  await app.undo()
  await app.saved((state) => state.tasks.length).toBe(0)
})

test('details can be typed while editing', async ({ app }) => {
  const { page } = app
  await app.addTask('Exercise', { due_date: await day(app, 2) })
  await app.open('/inbox', 'Inbox')
  const field = app.dialog.getByLabel('Task name')
  await app.nameOf('Exercise').click()
  await field.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' every day at 9:00 p2 @gym')
  await expect(app.dialog.locator('mark')).toHaveText(['every day', 'at 9:00', 'p2', '@gym'])
  await page.keyboard.press('Enter')
  await app.savedTask('Exercise').toMatchObject({ recurrence: 'FREQ=DAILY', due_time: '09:00', priority: 2, labels: ['gym'], due_date: await day(app, 2) })
  await expect(field).toHaveValue('Exercise')

  // Closing right away saves as well.
  await field.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' every monday')
  await page.keyboard.press('Escape')
  await app.savedTask('Exercise').toMatchObject({ recurrence: 'FREQ=WEEKLY;BYDAY=MO' })
})

test('words that were already in a name stay as they are', async ({ app }) => {
  await app.api('POST', '/tasks', { content: 'Plan friday party' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Plan friday party').click()
  await app.dialog.getByLabel('Task name').click()
  await expect(app.dialog.locator('mark')).toHaveCount(0)
  await app.page.keyboard.press('Escape')
  expect(await app.task('Plan friday party')).toMatchObject({ due_date: null })
})

test('completing a repeating task moves it on, and undo moves it back', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  await app.addTask('Water plants', { due_date: today, recurrence: 'FREQ=DAILY' })
  await app.open('/today', 'Today')
  await page.getByLabel('Complete Water plants').click()
  await expect(page.getByText(/Done, next up Tomorrow/)).toBeVisible()
  await app.savedTask('Water plants').toMatchObject({ due_date: await day(app, 1) })
  await app.undo()
  await app.savedTask('Water plants').toMatchObject({ due_date: today })
})

test('completed tasks can be reopened', async ({ app }) => {
  const { page } = app
  await app.addTask('Read book')
  await app.open('/inbox', 'Inbox')
  await page.getByLabel('Complete Read book').click()
  await app.savedTask('Read book').toBeNull()
  await app.open('/completed', 'Completed')
  const completed = async () => (await app.api('GET', '/tasks/completed')).map((task: { content: string; completed_at: number }) => [task.content, task.completed_at])
  const before = await completed()
  await page.getByLabel('Reopen Read book').click()
  await app.savedTask('Read book').not.toBeNull()
  await expect(page.getByText('Task reopened')).toBeVisible()
  await app.undo()
  await app.savedTask('Read book').toBeNull()
  // At the same time as before, so it counts for the same day.
  expect(await completed()).toEqual(before)
  await expect(page.getByLabel('Reopen Read book')).toBeVisible()
})

test('completing counts when leaving right after, and a second click cancels it', async ({ app }) => {
  const { page } = app
  await app.addTask('Alpha')
  await app.open('/inbox', 'Inbox')
  const check = page.getByLabel('Complete Alpha')
  // From within the page, as the second one has to be in time.
  await check.evaluate((button: HTMLElement) => { button.click(); setTimeout(() => button.click(), 50) })
  await page.waitForTimeout(700)
  expect(await app.task('Alpha')).toBeTruthy()
  await check.click()
  await page.reload()
  await app.savedTask('Alpha').toBeNull()
})

test('works with the keyboard alone', async ({ app }) => {
  const { page } = app
  for (const name of ['One', 'Two', 'Three']) await app.addTask(name)
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Three')).toBeVisible()
  await page.keyboard.press('j')
  await page.keyboard.press('j')
  await page.keyboard.press('3')
  await app.savedTask('Two').toMatchObject({ priority: 3 })
  await page.keyboard.press('d')
  await page.getByLabel('Type a date').fill('today')
  await page.keyboard.press('Enter')
  await app.savedTask('Two').toMatchObject({ due_date: await day(app, 0) })
  await expect.poll(() => page.evaluate(() => !!document.activeElement!.closest('[data-task]')), 'focus returns to the task').toBe(true)
  await page.keyboard.press('e')
  await app.savedTask('Two').toBeNull()
  expect(await page.evaluate(() => document.activeElement!.closest('[data-task]')?.textContent)).toContain('Three')
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Three')
})

test('has a menu on right click', async ({ app }) => {
  const { page } = app
  await app.addTask('Gamma')
  await app.open('/inbox', 'Inbox')
  await app.row('Gamma').click({ button: 'right' })
  await page.getByRole('button', { name: 'Priority Urgent' }).click()
  await app.savedTask('Gamma').toMatchObject({ priority: 1 })
  await app.row('Gamma').click({ button: 'right' })
  await page.getByRole('button', { name: 'Duplicate' }).click()
  await app.saved((state) => state.tasks.length).toBe(2)
  await app.row('Gamma').last().click({ button: 'right' })
  await page.getByRole('button', { name: 'Delete', exact: true }).click()
  await app.saved((state) => state.tasks.length).toBe(1)
})

test('all of a row opens the task', async ({ app }) => {
  const { page } = app
  await app.addTask('Two', { labels: ['work'] })
  await app.open('/inbox', 'Inbox')
  for (const [x, y] of [[0.5, 0.03], [0.5, 0.97], [0.995, 0.5]]) {
    const box = (await app.row('Two').boundingBox())!
    await page.mouse.click(box.x + box.width * x, box.y + box.height * y)
    await expect(app.dialog.getByLabel('Task name')).toHaveValue('Two')
    await page.keyboard.press('Escape')
    await app.closed()
  }
})

test('the message after adding opens the task', async ({ app }) => {
  await app.open('/upcoming', 'Upcoming')
  await app.quickAdd('Fresh one')
  await app.page.getByRole('button', { name: 'Open', exact: true }).click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Fresh one')
})

test('deleting can be undone, also for subtasks and comments', async ({ app }) => {
  const { page } = app
  const parent = await app.addTask('Undo me')
  await app.addTask('Child', { parent_id: parent.id })
  await app.api('POST', `/tasks/${parent.id}/comments`, { content: 'Keep this' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Undo me').click()
  await app.dialog.getByLabel('Task actions').click()
  await app.dialog.getByRole('button', { name: 'Delete task' }).click()
  await app.saved((state) => state.tasks.length).toBe(0)
  await expect(app.dialog).toHaveCount(0)
  await app.undo()
  await app.savedTask('Undo me').toMatchObject({ comment_count: 1 })
  expect(await app.task('Child')).toMatchObject({ parent_id: parent.id })
  await expect(app.row('Undo me').first()).toBeVisible()
  await expect(page.getByLabel('Complete Child')).toBeVisible()
})

test('the trash restores tasks, or deletes them for good', async ({ app }) => {
  const { page } = app
  const parent = await app.addTask('Old plan')
  await app.addTask('Part', { parent_id: parent.id })
  await app.api('DELETE', `/tasks/${parent.id}`)
  await app.open('/trash', 'Trash')
  await expect(page.getByText('1 subtask')).toBeVisible()
  await page.getByLabel('Restore Old plan').click()
  await app.savedTask('Part').not.toBeNull()
  await expect(page.getByText('The trash is empty')).toBeVisible()
  await app.api('DELETE', `/tasks/${parent.id}`)
  await page.reload()
  await page.getByLabel('Delete Old plan for good').click()
  await app.sure('Delete task')
  await expect(page.getByText('The trash is empty')).toBeVisible()
  expect(await app.api('GET', '/trash')).toHaveLength(0)
})

test('shows descriptions, links and comments', async ({ app }) => {
  const { page } = app
  await app.addTask('Pack books')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Pack books').click()
  await app.dialog.getByLabel('Description', { exact: true }).fill('Boxes from https://example.com/boxes')
  await app.dialog.getByLabel('Comment', { exact: true }).click()
  await expect(app.dialog.getByRole('link', { name: 'https://example.com/boxes' })).toBeVisible()
  await page.keyboard.type('Need about 12')
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByText('Need about 12')).toBeVisible()
  await app.savedTask('Pack books').toMatchObject({ comment_count: 1, description: 'Boxes from https://example.com/boxes' })
})

test('upcoming adds and moves tasks between days', async ({ app }) => {
  const { page } = app
  await app.addTask('Pack books', { due_date: await day(app, 0) })
  await app.addTask('Rent van', { due_date: await day(app, 1) })
  await app.open('/upcoming', 'Upcoming')
  await page.getByLabel(/^Add task on/).nth(2).click()
  await page.locator('section').getByLabel('Task name').fill('Pick up keys')
  await page.keyboard.press('Enter')
  await app.savedTask('Pick up keys').toMatchObject({ due_date: await day(app, 2) })
  await page.keyboard.press('Escape')
  await app.drag(app.nameOf('Pack books'), app.nameOf('Rent van'), { x: 12, y: 12 })
  await app.savedTask('Pack books').toMatchObject({ due_date: await day(app, 1) })
})

test('search finds tasks, and can add what it does not find', async ({ app }) => {
  const { page } = app
  await app.addTask('Pay rent')
  await app.open('/today', 'Today')
  await page.keyboard.press('/')
  await page.getByLabel('Search', { exact: true }).last().fill('rent')
  await page.locator('.results').getByText('Pay rent').click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Pay rent')
  await page.keyboard.press('Escape')
  await page.keyboard.press('/')
  await page.getByLabel('Search', { exact: true }).last().fill('Buy stamps tomorrow')
  await page.getByText('Add task “Buy stamps tomorrow”').click()
  await expect(app.dialog.locator('mark')).toHaveText(['tomorrow'])
  await page.keyboard.press('Enter')
  await app.savedTask('Buy stamps').toMatchObject({ due_date: await day(app, 1) })
})

test('completed tasks can be deleted', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  for (const name of ['Alpha', 'Beta', 'Gamma']) {
    const { id } = await app.addTask(name)
    await app.api('POST', `/tasks/${id}/complete`, { today })
  }
  await app.open('/completed', 'Completed')
  const rows = page.getByRole('button', { name: /^Reopen/ })
  await expect(rows).toHaveCount(3)
  await page.locator('li', { hasText: 'Beta' }).hover()
  await page.getByRole('button', { name: 'Delete Beta' }).click()
  await expect(rows).toHaveCount(2)
  await app.undo()
  await expect(rows).toHaveCount(3)
  await page.getByRole('button', { name: 'Alpha', exact: true }).click()
  await app.dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(rows).toHaveCount(2)
  await page.getByRole('button', { name: 'Delete all' }).click()
  await app.sure('Delete tasks')
  await expect(page.getByText('Nothing completed yet')).toBeVisible()
  await expect.poll(async () => (await app.api('GET', '/trash')).length).toBe(3)
})

test('opens links in names and descriptions', async ({ app }) => {
  const { page } = app
  await page.context().route('https://example.com/**', (route) => route.fulfill({ body: 'Elsewhere' }))
  await app.addTask('Read https://example.com/news today', { description: 'Or https://example.com/old' })
  await app.addTask('Milk')
  await app.open('/inbox', 'Inbox')
  const follow = async (name: string, within = page.locator('body')) => {
    const [opened] = await Promise.all([page.context().waitForEvent('page'), within.getByRole('link', { name }).click()])
    await expect(opened).toHaveURL(name)
    await opened.close()
  }
  const row = app.row('Read')
  await follow('https://example.com/news', row)
  await follow('https://example.com/old', row)
  await expect(app.dialog).toHaveCount(0)
  // The rest of it still opens the task, also with the keyboard.
  await row.getByText('Read').click({ position: { x: 5, y: 8 } })
  await expect(app.dialog).toBeVisible()
  const name = app.dialog.getByLabel('Task name')
  await expect(name).not.toBeFocused()
  await follow('https://example.com/news', app.dialog)
  await expect(name).not.toBeFocused()
  // While changing it, it's text like any other.
  await name.click({ position: { x: 5, y: 8 } })
  await expect(name).toBeFocused()
  await expect(app.dialog.getByRole('link', { name: 'https://example.com/news' })).toHaveCount(0)
  await name.fill('Read https://example.com/more')
  await name.press('Enter')
  await follow('https://example.com/more', app.dialog)
  await app.dialog.getByRole('button', { name: 'Close' }).click()
  await expect(app.dialog).toHaveCount(0)
  await app.nameOf('https://example.com/more').focus()
  await page.keyboard.press('Enter')
  await expect(name).toHaveValue('Read https://example.com/more')
  expect(await app.task('Milk')).toBeTruthy()
})

test('a repeat can end', async ({ app }) => {
  const { page } = app
  await app.addTask('Pills', { due_date: '2027-03-01', recurrence: 'FREQ=DAILY' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Pills').click()
  await app.dialog.getByRole('button', { name: /every day/i }).click()
  await page.getByLabel('Until').fill('2027-03-02')
  await page.getByLabel('Until').blur()
  await app.savedTask('Pills').toMatchObject({ recurrence: 'FREQ=DAILY;UNTIL=20270302' })
  await page.getByRole('combobox', { name: 'Repeat' }).selectOption({ label: 'Every weekday' })
  await app.savedTask('Pills').toMatchObject({ recurrence: 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;UNTIL=20270302' })
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await app.row('Pills').getByLabel('Complete Pills').click()
  await app.savedTask('Pills').toMatchObject({ due_date: '2027-03-02', completed_at: null })
  await app.row('Pills').getByLabel('Complete Pills').click()
  await app.saved((state) => state.tasks.filter((task) => task.content === 'Pills' && !task.completed_at).length).toBe(0)
})
