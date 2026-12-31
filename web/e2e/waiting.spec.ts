import { day, expect, newPerson, test } from './app'

test('waits until a day, typed or picked', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await app.quickAdd('Renew passport wait until next month', 'Buy paint')
  await app.savedTask('Renew passport').toMatchObject({ due_date: null, wait_until: expect.stringMatching(/-01$/) })
  await expect(app.row('Buy paint')).toBeVisible()
  await expect(app.row('Renew passport')).toHaveCount(0)

  await app.row('Buy paint').click({ button: 'right' })
  await page.getByRole('button', { name: 'Wait until…' }).click()
  await expect(page.getByLabel('Type a date or find a task')).toBeFocused()
  await page.keyboard.type('in 3 days')
  await page.keyboard.press('Enter')
  await expect(app.row('Buy paint')).toHaveCount(0)
  await expect(page.getByText(/^Task hidden until/)).toBeVisible()
  await app.savedTask('Buy paint').toMatchObject({ wait_until: await day(app, 3), due_date: null })
  await app.undo()
  await expect(app.row('Buy paint')).toBeVisible()
  await app.savedTask('Buy paint').toMatchObject({ wait_until: null })

  // Never a surprise, and found when searching.
  await page.getByRole('button', { name: '1 waiting' }).click()
  await expect(app.row('Renew passport')).toContainText('Waiting until')
  await page.keyboard.press('Control+k')
  await page.keyboard.type('passport')
  await expect(app.dialog.getByRole('option', { name: 'Renew passport' })).toContainText('Waiting')
  await page.keyboard.press('Enter')
  await app.dialog.getByRole('button', { name: /^Waiting: Until/ }).click()
  await page.getByLabel(/^Stop waiting until/).click()
  await app.savedTask('Renew passport').toMatchObject({ wait_until: null })
})

test('leaves out the date of the page while waiting', async ({ app }) => {
  await app.quickAdd('Renew passport wait until next month', 'Walk')
  await app.savedTask('Renew passport').toMatchObject({ due_date: null })
  await app.savedTask('Walk').toMatchObject({ due_date: await day(app, 0) })
})

test('waits for another task, also offline', async ({ app, context }) => {
  const { page } = app
  const paint = await app.addTask('Buy paint')
  await app.addTask('Paint the wall')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Paint the wall')).toBeVisible()
  await page.evaluate(() => navigator.serviceWorker?.ready)
  await context.setOffline(true)

  await app.nameOf('Paint the wall').click()
  await app.dialog.getByLabel('Task actions').click()
  await page.getByRole('button', { name: 'Wait until…' }).click()
  await page.getByLabel('Type a date or find a task').fill('buy')
  await page.locator('[popover] .menu').getByRole('button', { name: 'Buy paint' }).click()
  await expect(app.dialog.getByRole('button', { name: 'Until “Buy paint” is done' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(app.row('Paint the wall')).toHaveCount(0)
  await context.setOffline(false)
  await app.savedTask('Paint the wall').toMatchObject({ waits_for: paint.id })

  // It is back once the other one is done.
  await app.row('Buy paint').getByLabel('Complete Buy paint').click()
  await expect(page.getByText('“Paint the wall” is up next')).toBeVisible()
  await expect(app.row('Paint the wall')).toBeVisible()
  await app.undo()
  await expect(app.row('Buy paint')).toBeVisible()
  await expect(app.row('Paint the wall')).toHaveCount(0)
})

test('a repeating task lets go of what waits, and undo takes that back', async ({ app }) => {
  const today = await day(app, 0)
  const trash = await app.addTask('Collect trash', { due_date: today, recurrence: 'FREQ=WEEKLY' })
  await app.addTask('Clean the bin', { waits_for: trash.id, due_date: today })
  await app.open('/today', 'Today')
  await expect(app.row('Collect trash')).toBeVisible()
  await expect(app.row('Clean the bin')).toHaveCount(0)
  await app.row('Collect trash').getByLabel('Complete Collect trash').click()
  await expect(app.row('Clean the bin')).toBeVisible()
  await app.savedTask('Clean the bin').toMatchObject({ waits_for: null })
  await app.undo()
  await expect(app.row('Clean the bin')).toHaveCount(0)
  await app.savedTask('Clean the bin').toMatchObject({ waits_for: trash.id })
  await app.savedTask('Collect trash').toMatchObject({ due_date: today })
})

test('views sort and group, on every device', async ({ app, browser, server }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const add = (content: string, details = {}) => app.addTask(content, { project_id: project.id, ...details })
  await add('Banana', { priority: 2 })
  await add('Apple')
  await add('Cherry', { priority: 2 })
  await app.open('/project/' + project.id, 'Home')
  const names = page.locator('main [data-task] .content')
  await expect(names).toHaveText(['Banana', 'Apple', 'Cherry'])
  await page.getByRole('button', { name: 'View' }).click()
  await page.getByLabel('Sort by').selectOption('Name')
  await expect(names).toHaveText(['Apple', 'Banana', 'Cherry'])
  await page.getByLabel('Group by').selectOption('Priority')
  await expect(names).toHaveText(['Banana', 'Cherry', 'Apple'])
  await page.keyboard.press('Escape')
  // Dragging between groups changes the task.
  await app.drag(app.nameOf('Apple'), app.nameOf('Banana'), { x: 30, y: 8 })
  await app.savedTask('Apple').toMatchObject({ priority: 2 })
  await expect(names).toHaveText(['Apple', 'Banana', 'Cherry'])
  await page.getByRole('button', { name: /^View/ }).click()
  await page.getByRole('button', { name: 'Board' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: /^View\s*\(sorted by name, grouped by priority\)/ })).toBeVisible()

  // And a new task starts out right.
  await page.locator('section', { hasText: 'Urgent' }).getByRole('button', { name: 'Add task' }).click()
  await page.getByLabel('Task name').fill('Date')
  await page.keyboard.press('Enter')
  await app.savedTask('Date').toMatchObject({ priority: 1, project_id: project.id })

  const other = await newPerson(browser, server.url)
  await other.page.goto(server.url)
  await other.signIn()
  await other.open('/project/' + project.id, 'Home')
  await expect(other.page.getByRole('heading', { name: 'Urgent' })).toBeVisible()
  await other.page.getByRole('button', { name: /^View/ }).click()
  await other.page.getByRole('button', { name: 'Back to the usual view' }).click()
  await other.page.keyboard.press('Escape')
  await expect(other.page.getByRole('button', { name: 'View', exact: true })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Urgent' })).toHaveCount(0)
  await other.page.context().close()
})

test('sections still take tasks when sorted by date', async ({ app }) => {
  const project = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const { id: section_id } = await app.api('POST', `/projects/${project.id}/sections`, { name: 'Later' })
  await app.addTask('First', { project_id: project.id, due_date: '2030-01-01' })
  await app.addTask('Second', { project_id: project.id, section_id, due_date: '2030-01-02' })
  await app.api('PATCH', `/projects/${project.id}`, { view: { sort: 'date' } })
  await app.open('/project/' + project.id, 'Home')
  await app.drag(app.nameOf('First'), app.nameOf('Second'), { x: 30, y: 12 })
  await app.savedTask('First').toMatchObject({ section_id })
  await expect(app.page.locator('.sections .content')).toHaveText(['First', 'Second'])
})

test('groups today and other pages', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  await app.addTask('Write', { due_date: today, priority: 1, labels: ['desk'] })
  await app.addTask('Walk', { due_date: today })
  for (const [path, heading, group, title] of [['/today', 'Today', 'Label', '@desk'], ['/label/desk', '@desk', 'Priority', 'Urgent']]) {
    await app.open(path, heading)
    await page.getByRole('button', { name: 'View' }).click()
    await page.getByLabel('Group by').selectOption(group)
    await page.keyboard.press('Escape')
    await expect(page.getByRole('heading', { name: title, level: 2 })).toBeVisible()
    await expect(app.row('Write')).toBeVisible()
  }
  await app.saved((state) => state.user.settings.views).toEqual({ today: { group: 'label' }, label: { group: 'priority' } })
})

test('keeps the view of a page that was changed on another device', async ({ app }) => {
  const { page } = app
  await app.addTask('Write', { priority: 1, labels: ['desk'] })
  await app.open('/label/desk', '@desk')
  await expect(app.row('Write')).toBeVisible()
  // This page doesn't hear about it.
  await page.route('**/api/events', (route) => route.abort())
  await page.route('**/api/state', (route) => route.abort())
  await app.api('PATCH', '/me', { settings: { views: { today: { group: 'label' } } } })
  await page.getByRole('button', { name: 'View' }).click()
  const sent = page.waitForResponse((response) => response.url().endsWith('/api/me') && response.request().method() === 'PATCH')
  await page.getByLabel('Group by').selectOption('Priority')
  await sent
  await page.unroute('**/api/state')
  await app.saved((state) => state.user.settings.views).toEqual({ today: { group: 'label' }, label: { group: 'priority' } })
})

test('shows what is waiting, and for what', async ({ app }) => {
  const { page } = app
  const main = page.getByRole('navigation', { name: 'Main' })
  const paint = await app.addTask('Buy paint')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Buy paint')).toBeVisible()
  await expect(main.getByRole('link', { name: /^Waiting/ })).toHaveCount(0)
  const wall = await app.addTask('Paint the wall', { waits_for: paint.id })
  await app.addTask('Sand the wall', { parent_id: wall.id })
  await app.addTask('Renew passport', { wait_until: await day(app, 3) })
  await expect(app.row('Buy paint')).toContainText('1 waiting for this')

  // Without the subtask, which only waits along.
  await main.getByRole('link', { name: /^Waiting\s*2$/ }).click()
  await expect(page.getByRole('heading', { name: 'Waiting', level: 1 })).toBeVisible()
  await expect(page.locator('main [data-task] .content').filter({ hasNotText: 'Sand' })).toHaveText(['Renew passport', 'Paint the wall'])

  // From one to the other and back.
  await app.nameOf('Paint the wall').click()
  await expect(app.dialog.getByRole('button', { name: 'Complete task' })).toHaveCSS('border-style', 'dashed')
  await app.dialog.getByRole('note').getByRole('button', { name: 'Buy paint' }).click()
  const held = app.dialog.getByRole('list', { name: /^Waiting for this/ })
  await expect(held.getByRole('button')).toHaveText(['Paint the wall'])
  await held.getByRole('button').click()
  await expect(app.dialog.getByLabel('Task name').first()).toHaveValue('Paint the wall')
  await page.keyboard.press('Escape')

  await app.api('POST', `/tasks/${paint.id}/complete`, { today: await day(app, 0) })
  await expect(app.row('Paint the wall')).toHaveCount(0)
  await expect(main.getByRole('link', { name: /^Waiting\s*1$/ })).toBeVisible()
})
