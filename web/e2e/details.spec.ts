import { expect, test } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

const setDate = (days: number) => { const date = new Date(); date.setDate(date.getDate() + days); return date.toLocaleDateString('sv') }

test('the back button saves what was typed', async ({ app }) => {
  const { page } = app
  await app.quickAdd('Bake bread today')
  const history = await page.evaluate(() => window.history.length)
  await app.nameOf('Bake bread').click()
  await app.dialog.getByLabel('Description').fill('With rye')
  await page.goBack()
  await expect(app.dialog).toHaveCount(0)
  await app.saved((state) => state.tasks[0].description).toBe('With rye')
  await app.nameOf('Bake bread').click()
  await app.dialog.getByLabel('Task name').fill('Bake cake')
  await page.goBack()
  await app.savedTask('Bake cake').not.toBeNull()
  await app.nameOf('Bake cake').click()
  // Others would see a comment, so that waits.
  const comment = app.dialog.getByLabel('Comment', { exact: true })
  await comment.fill('Chocolate')
  await page.goBack()
  await expect(app.dialog).toHaveCount(0)
  await page.reload()
  await app.nameOf('Bake cake').click()
  await expect(comment).toHaveValue('Chocolate')
  expect((await app.state()).tasks[0].comment_count).toBe(0)
  await comment.press('Enter')
  await app.saved((state) => state.tasks[0].comment_count).toBe(1)
  await page.keyboard.press('Escape')
  // Opening and closing doesn't pile up steps to go back through.
  for (let i = 0; i < 3; i++) {
    await app.nameOf('Bake cake').click()
    await page.keyboard.press('Escape')
    await expect(app.dialog).toHaveCount(0)
  }
  expect(await page.evaluate(() => window.history.length)).toBeLessThanOrEqual(history + 1)
})

test('keeps a comment when the task is deleted while writing it', async ({ app }) => {
  const { page } = app
  await app.quickAdd('Short lived today')
  const { id } = (await app.savedTask('Short lived').not.toBeNull(), (await app.task('Short lived'))!)
  await app.nameOf('Short lived').click()
  await app.dialog.getByLabel('Comment', { exact: true }).fill('My thoughts')
  await app.api('DELETE', '/tasks/' + id)
  // The task may close right before this, which then offers to send it as well.
  const refused = page.getByText(/Couldn’t save “My thoughts”: it no longer exists/)
  await expect(async () => {
    if (!(await refused.isVisible())) await page.getByRole('button', { name: 'Send', exact: true }).click({ timeout: 1000 })
    await expect(refused).toBeVisible({ timeout: 1500 })
  }).toPass({ timeout: 10_000 })
  await expect(page.getByRole('button', { name: 'Copy text' })).toBeVisible()
})

test('Escape only closes the picker, and unfinished tasks can be continued', async ({ app }) => {
  const { page } = app
  await page.keyboard.press('q')
  await app.dialog.getByLabel('Task name').fill('Half done')
  await app.dialog.getByRole('button', { name: /Date|Today/ }).first().click()
  await expect(app.dialog.getByLabel('Type a date')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Half done')
  await app.dialog.getByLabel('Task name').focus()
  await page.keyboard.press('Escape')
  await expect(app.dialog).toHaveCount(0)
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Half done')
})

test('typing in the date picker keeps the time and repeat', async ({ app }) => {
  const { page } = app
  await app.addTask('Report', { due_date: setDate(3), due_time: '10:00', recurrence: 'FREQ=MONTHLY' })
  await app.open('/inbox', 'Inbox')
  for (const [text, expected] of [
    ['9:00', { due_date: setDate(3), due_time: '09:00', recurrence: 'FREQ=MONTHLY' }],
    ['in 5 days', { due_date: setDate(5), due_time: '09:00', recurrence: 'FREQ=MONTHLY' }],
  ] as const) {
    await app.nameOf('Report').focus()
    await page.keyboard.press('d')
    await page.getByLabel('Type a date').fill(text)
    await page.keyboard.press('Enter')
    await app.saved(({ tasks: [{ due_date, due_time, recurrence }] }) => ({ due_date, due_time, recurrence })).toEqual(expected)
  }
})

test('a time for several tasks keeps their dates, and dates can be removed', async ({ app }) => {
  const { page } = app
  await app.addTask('A', { due_date: setDate(3) })
  await app.addTask('B', { due_date: setDate(6) })
  await app.open('/inbox', 'Inbox')
  const select = async () => { for (const name of ['A', 'B']) await app.nameOf(name).click({ modifiers: ['ControlOrMeta'] }) }
  await select()
  await page.getByRole('toolbar').getByRole('button', { name: 'Date', exact: true }).click()
  await page.getByLabel('Time').fill('09:00')
  // Once the picker closes, which takes care of every step at once.
  await page.keyboard.press('Escape')
  await app.saved((state) => state.tasks.map((task) => [task.due_date, task.due_time])).toEqual([[setDate(3), '09:00'], [setDate(6), '09:00']])
  await page.getByRole('toolbar').getByRole('button', { name: 'Date', exact: true }).click()
  await page.getByRole('button', { name: 'Remove date' }).click()
  await app.saved((state) => state.tasks.map((task) => task.due_date)).toEqual([null, null])
})

test('undoing a repeating task keeps the progress of its subtasks', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Clean', { due_date: setDate(0), recurrence: 'FREQ=WEEKLY' })
  for (const content of ['Kitchen', 'Hall']) await app.addTask(content, { parent_id: id })
  await app.open('/inbox', 'Inbox')
  await page.getByLabel('Complete Kitchen').click()
  await expect(app.row('Clean').first()).toContainText('1/2')
  await page.getByLabel('Complete Clean').click()
  await expect(app.row('Clean').first()).toContainText('0/2')
  await app.undo()
  await expect(app.row('Clean').first()).toContainText('1/2')
  await app.saved((state) => state.tasks.filter((task) => task.completed_at).map((task) => task.content)).toEqual(['Kitchen'])
})

test('links to tasks that this device does not know, or that are completed', async ({ app }) => {
  const { page } = app
  await page.waitForTimeout(400)
  await page.route('**/api/events', (route) => route.abort())
  const { id } = await app.addTask('From my phone', { description: 'All of it' })
  await app.open(`/today?task=${id}`, 'Today')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('From my phone')
  await page.keyboard.press('Escape')
  await app.api('POST', `/tasks/${id}/complete`, { today: setDate(0) })
  await page.goto(`${app.url}/today?task=${id}`)
  await expect(app.dialog.getByRole('heading', { name: 'From my phone' })).toBeVisible()
  await expect(app.dialog.getByText('All of it')).toBeVisible()
  await app.dialog.getByRole('button', { name: 'Reopen' }).click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('From my phone')
  await page.goto(`${app.url}/today?task=nonsense`)
  await expect(page.getByText('That task was deleted')).toBeVisible()
})

test('finds completed tasks', async ({ app }) => {
  const { page } = app
  for (const content of ['Buy milk', 'Call mom']) {
    const { id } = await app.addTask(content)
    await app.api('POST', `/tasks/${id}/complete`, { today: setDate(0) })
  }
  await app.open('/completed', 'Completed')
  await expect(page.getByText('Buy milk')).toBeVisible()
  await page.getByLabel('Find a completed task').fill('MOM')
  await expect(page.getByText('Buy milk')).toHaveCount(0)
  await page.getByRole('button', { name: 'Call mom', exact: true }).click()
  await expect(app.dialog.getByRole('heading', { name: 'Call mom' })).toBeVisible()
})

test('odd addresses', async ({ app }) => {
  await app.open('/label/100%', '@100%')
  await app.page.goto(app.url + '/reset/abc')
  await expect(app.page.getByRole('heading', { name: 'This link no longer works' })).toBeVisible()
})

test('moves tasks and projects with the keyboard', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  for (const name of ['P1', 'P2']) await app.api('POST', '/projects', { name, color: 'red', layout: 'list' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Three').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await page.keyboard.press('Alt+ArrowUp')
  const names = () => page.locator('main [data-open] .content').allTextContents()
  await expect.poll(names).toEqual(['Three', 'One', 'Two'])
  await page.reload()
  await expect.poll(names).toEqual(['Three', 'One', 'Two'])
  await page.getByRole('link', { name: 'P2' }).focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect.poll(() => page.locator('.projects a').allInnerTexts().then((texts) => texts.map((text) => text.trim()))).toEqual(['P2', 'P1'])
})

test('menus work with the arrow keys right away', async ({ app }) => {
  const { page } = app
  await app.quickAdd('Menu today')
  await app.row('Menu').hover()
  await app.row('Menu').getByLabel('More actions').focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: 'Open', exact: true }).first()).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(page.getByRole('group', { name: 'Date' }).getByRole('button').first()).toBeFocused()
})

test('selects several tasks by tapping', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const { newPerson } = await import('./app')
  const app = await newPerson(browser, server.url, { viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true })
  await app.signUp()
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content, { due_date: setDate(0) })
  await app.page.reload()
  await app.nameOf('One').tap()
  await app.dialog.getByLabel('Task actions').tap()
  await app.page.getByRole('button', { name: 'Select', exact: true }).tap()
  await expect(app.page.getByText('1 selected')).toBeVisible()
  await app.nameOf('Three').tap()
  await expect(app.page.getByText('2 selected')).toBeVisible()
  await app.page.getByRole('toolbar').getByLabel('Complete').tap()
  await app.saved((state) => state.tasks.map((task) => task.content)).toEqual(['Two'])
  await app.page.context().close()
})

test('asking the server goes on after a change in between', async ({ app }) => {
  const { page } = app
  await page.goto(app.url + '/settings/account')
  await page.getByLabel('Name', { exact: true }).fill('Anna B')
  let hold = true
  let reached = () => {}
  let go = () => {}
  const isHeld = new Promise<void>((resolve) => (reached = resolve))
  const released = new Promise<void>((resolve) => (go = resolve))
  await page.route('**/api/state', async (route) => {
    if (hold) { hold = false; reached(); await released }
    await route.continue()
  })
  await page.getByRole('button', { name: 'Save name' }).click()
  await isHeld
  await page.getByRole('button', { name: /^Add task/ }).first().click()
  await page.keyboard.type('Bread')
  await page.keyboard.press('Enter')
  go()
  await expect(page.getByText('Name saved')).toBeVisible()
  await expect.poll(async () => (await app.state()).tasks.some(({ content }) => content === 'Bread')).toBe(true)
})
