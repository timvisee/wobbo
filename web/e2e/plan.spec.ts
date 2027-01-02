import { day, expect, newPerson, test, type App } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

const card = (app: App) => app.page.locator('article')
const title = (app: App, text: string) => expect(app.page.getByRole('article').getByRole('heading', { name: text })).toBeVisible()
const due = async (app: App, content: string) => { const task = await app.task(content); return task && [task.due_date, task.recurrence] }

test('plans the day one task at a time', async ({ app }) => {
  const { page } = app
  const [last, today, tomorrow] = await Promise.all([day(app, -3), day(app, 0), day(app, 1)])
  await app.addTask('Overdue', { due_date: last, due_time: '09:00' })
  await app.addTask('Daily', { due_date: last, recurrence: 'FREQ=DAILY', priority: 3 })
  await app.addTask('Old plan', { due_date: await day(app, -2) })
  await app.addTask('Call back', { due_date: today })
  await app.addTask('Call later', { due_date: today })
  await app.addTask('Big idea', { priority: 1 })
  await app.addTask('Someday')
  await app.open('/today', 'Today')
  await page.getByRole('link', { name: 'plan your day' }).click()

  await title(app, 'Overdue')
  await expect(card(app)).toContainText('1 of 6')
  await page.keyboard.press('1')
  // What repeats keeps doing that.
  await title(app, 'Daily')
  await page.getByRole('button', { name: /Skip it/ }).click()
  await app.saved(async () => await due(app, 'Daily')).toEqual([tomorrow, 'FREQ=DAILY'])
  await title(app, 'Old plan')
  await page.getByRole('button', { name: /Let it go/ }).click()
  await app.saved(async () => await due(app, 'Old plan')).toEqual([null, null])

  // Every step can be taken back.
  await title(app, 'Call back')
  await page.keyboard.press('Backspace')
  await title(app, 'Old plan')
  await app.saved(async () => await due(app, 'Old plan')).toEqual([await day(app, -2), null])
  await page.keyboard.press('2')
  await app.saved(async () => await due(app, 'Old plan')).toEqual([tomorrow, null])

  await title(app, 'Call back')
  await page.keyboard.press('e')
  await title(app, 'Call later')
  await page.getByRole('button', { name: 'Back', exact: true }).click()
  await title(app, 'Call back')
  await app.saved((state) => state.tasks.find((task) => task.content === 'Call back')?.completed_at ?? null).toBe(null)
  await page.keyboard.press('1')

  // Another day, with a time.
  await title(app, 'Call later')
  await page.keyboard.press('3')
  await page.getByLabel('Type a date').fill('in 10 days 15:00')
  await page.keyboard.press('Enter')
  await app.savedTask('Call later').toMatchObject({ due_date: await day(app, 10), due_time: '15:00' })
  await title(app, 'Big idea')
  await expect(page.getByText('2 planned')).toBeVisible()
  await page.keyboard.press('1')

  await expect(page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  const rows = () => page.locator('main [data-task] [data-open]').allTextContents().then((all) => all.map((text) => text.trim().split(/\s{2,}/)[0]))
  await expect.poll(rows).toEqual(['Overdue', 'Big idea', 'Call back'])
  await app.nameOf('Call back').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect.poll(rows).toEqual(['Overdue', 'Call back', 'Big idea'])
  await expect(app.nameOf('Call back')).toBeFocused()
  await page.getByRole('button', { name: 'Start my day' }).click()
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await expect.poll(rows).toEqual(['Overdue', 'Call back', 'Big idea'])
  await expect(page.getByRole('link', { name: 'plan your day' })).toHaveCount(0)
  await app.saved((state) => state.user.settings.planned?.date).toBe(today)
  await page.reload()
  await expect.poll(rows).toEqual(['Overdue', 'Call back', 'Big idea'])
})

test('the order can be changed by dragging', async ({ app }) => {
  const { page } = app
  for (const name of ['One', 'Two', 'Three']) await app.addTask(name, { due_date: await day(app, 0) })
  await app.open('/plan', /^(Good|Still up)/)
  await page.getByRole('button', { name: 'That’s enough' }).click()
  await expect(app.nameOf('Three')).toBeVisible()
  await app.drag(app.nameOf('Three'), app.nameOf('One'), { x: 12, y: 2 })
  await app.saved((state) => state.user.settings.planned.ids.map((id: string) => state.tasks.find((task) => task.id === id)?.content)).toEqual(['Three', 'One', 'Two'])
  // It is remembered, and can be done again.
  await app.open('/plan', 'Your day')
  await page.getByRole('button', { name: 'Go through it again' }).click()
  await expect(card(app)).toContainText('1 of 3')
})

test('the suggestion can be put off, or turned off', async ({ app }) => {
  const { page } = app
  const link = page.getByRole('link', { name: 'plan your day' })
  await app.open('/today', 'Today')
  await expect(link).toHaveCount(0)
  await app.addTask('Late', { due_date: await day(app, -1) })
  await expect(link).toBeVisible()
  await page.getByRole('button', { name: 'Not today' }).click()
  await expect(link).toHaveCount(0)
  await app.saved(async (state) => state.user.settings.plan_later).toBe(await day(app, 0))
  await app.api('PATCH', '/me', { settings: { plan_later: null } })
  await expect(link).toBeVisible()
  await app.open('/settings', 'Settings')
  await page.getByLabel(/Suggest planning my day/).uncheck()
  await app.saved((state) => state.user.settings.plan_hint).toBe(false)
  await page.getByRole('link', { name: 'Today' }).first().click()
  await expect(app.row('Late')).toBeVisible()
  await expect(link).toHaveCount(0)
})

test('works offline, and across devices', async ({ app, browser }) => {
  const { page } = app
  await app.addTask('First', { due_date: await day(app, -1) })
  await app.addTask('Second', { due_date: await day(app, -1) })
  await app.open('/plan', /^(Good|Still up)/)
  await title(app, 'First')
  // Both are here before the connection goes away.
  await expect(card(app)).toContainText('1 of 2')
  await page.context().setOffline(true)
  await page.keyboard.press('2')
  await title(app, 'Second')
  await page.keyboard.press('1')
  await expect(page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  await page.context().setOffline(false)
  await app.savedTask('First').toMatchObject({ due_date: await day(app, 1) })
  await app.saved((state) => state.user.settings.planned?.ids.length).toBe(1)

  const other = await newPerson(browser, app.url)
  await other.page.goto(app.url + '/plan')
  await other.signIn()
  await other.page.goto(app.url + '/plan')
  await expect(other.page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  await expect(other.row('Second')).toBeVisible()
  await other.page.context().close()
})

test('compares the day with what is usual', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  // Two a day, for some weeks.
  for (let back = 1; back <= 32; back++) for (let i = 0; i < 2; i++) {
    const { id } = await app.addTask(`Done ${back} ${i}`)
    await app.api('POST', `/tasks/${id}/complete`, { today, due_date: null, at: Date.now() - back * 86_400_000 })
  }
  for (const name of ['One', 'Two', 'Three']) await app.addTask(name, { due_date: today })
  await app.open('/plan', /^(Good|Still up)/)
  await expect(page.getByText('Nothing planned yet. You usually finish about 2 on a')).toBeVisible()
  await page.getByRole('button', { name: 'That’s enough' }).click()
  await expect(page.getByText(/3 planned, and you usually finish about 2 .* Maybe something can wait/)).toBeVisible()
})

test('chores for when it suits come up too, and join the day when chosen', async ({ app }) => {
  const { page } = app
  await app.addTask('Call back', { due_date: await day(app, 0) })
  await app.addTask('Clean the oven', { due_date: await day(app, 2), recurrence: 'FREQ=WEEKLY;INTERVAL=4;FLEX=1' })
  await app.addTask('Wash the car', { due_date: await day(app, 25), recurrence: 'FREQ=WEEKLY;INTERVAL=4;FLEX=1' })
  await app.open('/today', 'Today')
  await expect(page.getByRole('heading', { name: 'Good time for' })).toBeVisible()
  await page.goto(app.url + '/plan')
  await title(app, 'Call back')
  await expect(card(app)).toContainText('1 of 2')
  await page.keyboard.press('1')
  await title(app, 'Clean the oven')
  await page.keyboard.press('1')
  await expect(page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  await expect(app.row('Clean the oven')).toBeVisible()
  await page.getByRole('link', { name: /Start my day/ }).or(page.getByRole('button', { name: /Start my day/ })).click()
  await expect(app.row('Clean the oven')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Good time for' })).toHaveCount(0)
  expect((await app.task('Clean the oven'))!.due_date).toBe(await day(app, 2))
})

test('skipping moves everything along, like completing does', async ({ app }) => {
  const { page } = app
  await app.addTask('Birthday', { due_date: '2024-02-29', recurrence: 'FREQ=YEARLY' })
  await app.addTask('Water', { due_date: await day(app, -1), recurrence: 'FREQ=DAILY', wait_until: await day(app, -3) })
  await app.open('/plan', /^(Good|Still up)/)
  await title(app, 'Birthday')
  await page.getByRole('button', { name: /Skip it/ }).click()
  await title(app, 'Water')
  await app.saved(async () => (await app.task('Birthday'))!.due_date).not.toBe('2024-02-29')
  // It would be on the 28th from then on.
  const { due_date, recurrence } = (await app.task('Birthday'))!
  expect(recurrence).toBe(due_date!.endsWith('28') ? 'FREQ=YEARLY;BYMONTHDAY=29' : 'FREQ=YEARLY')
  await page.getByRole('button', { name: /Skip it/ }).click()
  await app.savedTask('Water').toMatchObject({ due_date: await day(app, 1), wait_until: await day(app, -1) })
  await page.keyboard.press('Backspace')
  await app.savedTask('Water').toMatchObject({ due_date: await day(app, -1), wait_until: await day(app, -3) })
})

test('waits for the latest tasks before the day is finished', async ({ app }) => {
  const { page } = app
  await app.addTask('Known', { due_date: await day(app, -1) })
  await app.open('/plan', /^(Good|Still up)/)
  await title(app, 'Known')
  await page.waitForTimeout(1500) // Until it's stored on this device.
  // The server is slow to tell about another one.
  let answer = () => {}
  const slow = new Promise<void>((resolve) => (answer = resolve))
  await page.route('**/api/state*', async (route) => { await slow; await route.continue() })
  await app.addTask('New elsewhere', { due_date: await day(app, -1) })
  await page.reload()
  await title(app, 'Known')
  await page.keyboard.press('1')
  await expect(page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  answer()
  await title(app, 'New elsewhere')
  await expect(card(app)).toContainText('2 of 2')
  await page.keyboard.press('1')
  await expect(page.getByRole('heading', { name: 'Your day', level: 1 })).toBeVisible()
  await app.saved((state) => state.user.settings.planned?.ids.length).toBe(2)
})

test('completes a task with its checkbox', async ({ app }) => {
  const { page } = app
  await app.addTask('Water the plants', { due_date: await day(app, 0), priority: 1 })
  await app.addTask('Call back', { due_date: await day(app, 0) })
  await app.open('/plan', /^(Good|Still up)/)
  await title(app, 'Water the plants')
  await card(app).getByRole('checkbox', { name: 'Complete Water the plants' }).click()
  await title(app, 'Call back')
  await app.saved((state) => state.tasks.some((task) => task.content === 'Water the plants' && !task.completed_at)).toBe(false)
  // It can be taken back, like other choices.
  await page.getByRole('button', { name: 'Back', exact: true }).click()
  await title(app, 'Water the plants')
  await expect(card(app).getByRole('checkbox', { name: 'Complete Water the plants' })).not.toBeChecked()
})
