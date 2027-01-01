import { day, expect, newPerson, test } from './app'

test('moves everything overdue to today at once', async ({ app }) => {
  const { page } = app
  const [last, today] = [await day(app, -3), await day(app, 0)]
  await app.addTask('Pay rent', { due_date: last, due_time: '09:00' })
  await app.addTask('Water plants', { due_date: last, recurrence: 'FREQ=WEEKLY' })
  await app.addTask('Call', { due_date: today })
  await app.open('/today', 'Today')
  await expect(page.getByRole('heading', { name: 'Overdue 2' })).toBeVisible()
  await page.getByRole('button', { name: 'Move to today' }).click()
  await expect(page.getByRole('heading', { name: /Overdue/ })).toHaveCount(0)
  await app.savedTask('Pay rent').toMatchObject({ due_date: today, due_time: '09:00' })
  await app.savedTask('Water plants').toMatchObject({ due_date: today, recurrence: 'FREQ=WEEKLY' })
  await app.undo()
  await app.savedTask('Water plants').toMatchObject({ due_date: last })
  await expect(page.getByRole('heading', { name: 'Overdue 2' })).toBeVisible()
  // Or to a day of choice.
  await page.getByRole('button', { name: 'Other day' }).click()
  await page.getByRole('button', { name: /^Tomorrow/ }).first().click()
  await app.savedTask('Pay rent').toMatchObject({ due_date: await day(app, 1), due_time: '09:00' })
})

test('counts what is done today, and tells what is next', async ({ app }) => {
  const { page } = app
  await app.addTask('Call', { due_date: await day(app, 0) })
  await app.addTask('Mail', { due_date: await day(app, 0) })
  await app.addTask('Pack bags', { due_date: await day(app, 1) })
  await app.addTask('Buy tickets', { due_date: await day(app, 1) })
  await app.addTask('Far away', { due_date: await day(app, 9) })
  await app.open('/today', 'Today')
  await expect(page.getByText('completed today')).toHaveCount(0)
  await page.getByLabel('Complete Call').click()
  await expect(page.getByRole('link', { name: '1 of 5 completed today' })).toBeVisible()
  await page.getByLabel('Complete Mail').click()
  await expect(page.getByText('You’re done for today')).toBeVisible()
  await expect(page.getByText('You completed 2 tasks.')).toBeVisible()
  await page.getByRole('link', { name: 'Tomorrow Pack bags and 1 more' }).click()
  await expect(page.getByRole('heading', { name: 'Upcoming', level: 1 })).toBeVisible()
})

test('keeps long lists in upcoming short, and shows what comes later', async ({ app }) => {
  const { page } = app
  const last = await day(app, -2)
  await app.addTask('Someday', { due_date: await day(app, 60) })
  await page.evaluate(async (due_date) => {
    for (let i = 0; i < 12; i++) await fetch('/api/tasks', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ content: `Old ${i}`, due_date }) })
  }, last)
  await app.open('/upcoming', 'Upcoming')
  await expect(app.row('Old')).toHaveCount(5)
  await page.getByRole('button', { name: 'Show 7 more' }).click()
  await expect(app.row('Old')).toHaveCount(12)
  await page.getByRole('button', { name: 'Show less' }).click()
  await expect(app.row('Old')).toHaveCount(5)
  await expect(page.getByRole('heading', { name: 'Later 1' })).toBeVisible()
  await expect(app.row('Someday')).toBeVisible()
  // Going to a day marks it.
  const strip = page.getByRole('group', { name: 'Go to day' }).getByRole('button')
  await strip.nth(3).click()
  await expect(strip.nth(3)).toHaveClass(/current/)
  // Dragging out of a list that is cut short only moves that task.
  await page.locator('main').evaluate((main) => main.scrollTo(0, 0))
  await app.drag(app.nameOf('Old 3'), page.getByRole('heading', { name: /^Today/ }), { x: 40, y: 38 })
  await app.savedTask('Old 3').toMatchObject({ due_date: await day(app, 0) })
  expect((await app.state()).tasks.filter(({ due_date }) => due_date === last)).toHaveLength(11)
})

test('shows adding a whole list as one activity', async ({ app }) => {
  const { page } = app
  for (const name of ['Milk', 'Bread', 'Eggs', 'Tea']) await app.addTask(name)
  await app.open('/activity', 'Activity')
  const entries = page.locator('main li')
  await expect(entries).toHaveCount(1)
  await expect(entries).toContainText('You added 4 tasks')
  await entries.getByRole('button', { name: 'Tea, Eggs, Bread, Milk' }).click()
  await entries.getByRole('button', { name: 'Bread', exact: true }).click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Bread')
})

test('leaves tasks of others alone, and can leave them out', async ({ app, browser }) => {
  const { page } = app
  const [last, today] = [await day(app, -2), await day(app, 0)]
  const menu = page.getByRole('button', { name: /^View/ }), others = page.getByLabel('Show tasks of others')
  await menu.click()
  await expect(page.getByLabel('Show waiting tasks')).toBeVisible()
  await expect(others).toHaveCount(0)
  await page.keyboard.press('Escape')

  const { id: project_id } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const { token } = await app.api('POST', `/projects/${project_id}/invites`)
  const ben = await newPerson(browser, app.url)
  await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`)
  const { user } = await ben.state()
  await app.addTask('Mine', { project_id, due_date: last, assignee_id: (await app.state()).user.id })
  await app.addTask('Anyone', { project_id, due_date: last })
  await app.addTask('His', { project_id, due_date: last, assignee_id: user.id })
  await app.addTask('His today', { project_id, due_date: today, assignee_id: user.id })
  const count = page.locator('aside').getByRole('link', { name: /^Today/ })
  // They are left out, and the page says so.
  await expect(count).toContainText('2')
  await expect(app.row('His')).toHaveCount(0)
  await page.getByRole('button', { name: '2 for others' }).click()
  await expect(count).toContainText('4')

  // Only what is yours moves, and what is left says that it isn't.
  await page.getByRole('button', { name: 'Move yours to today' }).click()
  await app.savedTask('Mine').toMatchObject({ due_date: today })
  await app.savedTask('Anyone').toMatchObject({ due_date: today })
  expect(await app.task('His')).toMatchObject({ due_date: last })
  await expect(page.getByRole('button', { name: 'Move theirs to today' })).toBeVisible()
  await page.getByRole('button', { name: 'Other day' }).click()
  await expect(page.getByText('These are assigned to others.')).toBeVisible()
  await page.keyboard.press('Escape')

  await menu.click()
  await others.uncheck()
  await page.keyboard.press('Escape')
  await expect(app.row('His')).toHaveCount(0)
  await expect(app.row('Anyone')).toBeVisible()
  await expect(count).toContainText('2')
  await app.saved((state) => state.user.settings.views).toEqual({ today: {} })
  await page.getByLabel('Complete Mine').click()
  // The other one moves up once this is gone.
  await expect(app.row('Mine')).toHaveCount(0)
  await page.getByLabel('Complete Anyone').click()
  await expect(page.getByText('You’re done for today')).toBeVisible()

  // Each page has its own choice.
  await app.open('/upcoming', 'Upcoming')
  await expect(app.row('Mine')).toHaveCount(0)
  await page.getByRole('button', { name: '2 for others' }).click()
  await expect(app.row('His')).toHaveCount(2)
  const strip = page.getByRole('group', { name: 'Go to day' }).getByRole('button')
  await expect(strip.first()).toHaveAttribute('title', '1 task')
  await menu.click()
  await others.uncheck()
  await page.keyboard.press('Escape')
  await expect(app.row('His')).toHaveCount(0)
  await expect(strip.first()).toHaveAttribute('title', 'Nothing yet')
  await ben.page.context().close()
})
