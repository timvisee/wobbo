import { day, expect, newPerson, PASSWORD, test, type App } from './app'

const FLEX = 'FREQ=WEEKLY;INTERVAL=2;FLEX=1'

test('repeats roughly', async ({ app }) => {
  const { page } = app
  await app.addTask('Early', { due_date: await day(app, 9), recurrence: FLEX })
  await app.addTask('Late', { due_date: await day(app, -9), recurrence: FLEX })
  await app.quickAdd('Clean oven every ~2 weeks')
  await app.savedTask('Clean oven').toMatchObject({ recurrence: FLEX, due_date: await day(app, 0) })
  await app.open('/today', 'Today')
  await expect(page.getByRole('heading', { name: 'Good time for' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Overdue' })).toHaveCount(0)
  await expect(page.locator('main [data-task]')).toContainText(['Late', 'Clean oven'])
  await expect(app.row('Late')).toContainText('Been a while, not done yet')
  await expect(app.row('Early')).toHaveCount(0)

  await page.getByRole('button', { name: 'Complete Late' }).click()
  await expect(page.getByText(/Done, again around/)).toBeVisible()
  await expect(app.row('Late')).toHaveCount(0)
  await app.savedTask('Late').toMatchObject({ due_date: await day(app, 14) })
  await app.undo()
  await expect(app.row('Late')).toContainText('Been a while, not done yet')
  await app.savedTask('Late').toMatchObject({ due_date: await day(app, -9), last_done_at: null })

  // They stay with today, rather than being overdue.
  await app.open('/upcoming', 'Upcoming')
  await expect(page.getByRole('heading', { name: 'Overdue' })).toHaveCount(0)
  await expect(page.locator(`[id="${await day(app, 0)}"]`)).toContainText('Late')
})

test('makes a repeating task flexible in the date picker', async ({ app }) => {
  await app.addTask('Vacuum', { due_date: await day(app, 0), recurrence: 'FREQ=WEEKLY' })
  await app.open('/today', 'Today')
  await app.nameOf('Vacuum').click()
  await app.dialog.getByRole('button', { name: /every week/ }).click()
  const roughly = app.dialog.getByRole('checkbox', { name: /Roughly/ })
  await roughly.check()
  await app.savedTask('Vacuum').toMatchObject({ recurrence: 'FREQ=WEEKLY;FLEX=1' })
  await expect(app.dialog.getByText('never overdue')).toBeVisible()
  await roughly.uncheck()
  await app.savedTask('Vacuum').toMatchObject({ recurrence: 'FREQ=WEEKLY' })
  // Not for what is on several days.
  await app.dialog.getByRole('combobox', { name: 'Repeat' }).selectOption({ label: 'Every weekday' })
  await expect(roughly).toHaveCount(0)
})

/** Bob joins a project of Anna. */
async function join(app: App, browser: Parameters<typeof newPerson>[0], project: string) {
  const { token } = await app.api('POST', `/projects/${project}/invites`)
  const bob = await newPerson(browser, app.url)
  await bob.page.goto(`${app.url}/invite/${token}`)
  await bob.page.getByLabel('Name').fill('Bob')
  await bob.page.getByLabel('Email').fill('bob@example.com')
  await bob.page.getByLabel('Password').fill(PASSWORD)
  await bob.page.getByRole('button', { name: 'Create account' }).click()
  await expect(bob.page.getByLabel('Password')).toHaveCount(0)
  return bob
}

test('takes turns, also offline', async ({ app, browser }) => {
  const { page } = app
  const { id: project } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  const bob = await join(app, browser, project)
  await app.addTask('Dishes', { project_id: project, due_date: await day(app, 0), recurrence: 'FREQ=DAILY' })
  await app.addTask('Once', { project_id: project })
  const people = (await app.state()).members[project]
  const [anna, bobs] = ['Anna', 'Bob'].map((name) => people.find((person) => person.name === name)!.id)
  await app.open(`/project/${project}`, 'House')

  // Only offered when a task repeats.
  await app.nameOf('Once').click()
  await app.dialog.getByRole('button', { name: 'Assign' }).click()
  await expect(app.dialog.getByRole('button', { name: 'Bob' })).toBeVisible()
  await expect(app.dialog.getByRole('button', { name: 'Take turns' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await app.dialog.getByLabel('Close').click()

  await app.nameOf('Dishes').click()
  await app.dialog.getByRole('button', { name: 'Assign' }).click()
  await app.dialog.getByRole('button', { name: 'Take turns…' }).click()
  const start = app.dialog.getByRole('button', { name: 'Take turns', exact: true })
  // Bob first.
  await app.dialog.getByRole('button', { name: /^Anna, number/ }).click()
  await expect(app.dialog.getByRole('button', { name: 'Pick at least two' })).toBeDisabled()
  await app.dialog.getByRole('button', { name: 'Anna', exact: true }).click()
  await start.click()
  await app.savedTask('Dishes').toMatchObject({ turns: [bobs, anna], assignee_id: bobs })
  const turn = app.dialog.getByRole('button', { name: /then/ })
  await expect(turn).toContainText(/Bob\s*then Anna/)

  await turn.click()
  await app.dialog.getByRole('button', { name: /Skip Bob’s turn/ }).click()
  await expect(turn).toContainText(/Anna\s*then Bob/)
  await app.savedTask('Dishes').toMatchObject({ assignee_id: anna, due_date: await day(app, 0) })
  await app.dialog.getByLabel('Close').click()

  // Both do it, one of them offline. That counts once.
  await page.context().setOffline(true)
  await page.getByRole('button', { name: 'Complete Dishes' }).click()
  await expect(page.getByText('Done, next up Bob, Tomorrow')).toBeVisible()
  await bob.api('POST', `/tasks/${(await bob.task('Dishes'))!.id}/complete`, { today: await day(app, 0), due_date: await day(app, 0) })
  await page.context().setOffline(false)
  await expect(page.getByText(/offline/i)).toHaveCount(0, { timeout: 20_000 })
  await app.savedTask('Dishes').toMatchObject({ assignee_id: bobs, due_date: await day(app, 1) })

  // Undo gives the turn back.
  await page.getByRole('button', { name: 'Complete Dishes' }).click()
  await app.savedTask('Dishes').toMatchObject({ assignee_id: anna, due_date: await day(app, 2) })
  await app.undo()
  await app.savedTask('Dishes').toMatchObject({ assignee_id: bobs, due_date: await day(app, 1) })
  await bob.page.context().close()
})
