import { day, expect, joinProject, test } from './app'

const FLEX = 'FREQ=WEEKLY;INTERVAL=2;FLEX=1'

test('features can be turned off, and on again', async ({ app }) => {
  test.setTimeout(70_000)
  const { page } = app
  const toggle = (name: string) => page.getByRole('region', { name: 'Features' }).getByRole('checkbox', { name })
  const menuOf = async (task: string) => { await app.nameOf(task).click({ button: 'right' }); return page.locator('.menu:visible').last() }
  const inSearch = async (query: string, name: string, count: number) => {
    await page.keyboard.press('/')
    await page.getByRole('combobox', { name: 'Search' }).fill(query)
    await expect(page.getByRole('option', { name: /^Add task/ })).toBeVisible()
    await expect(page.getByRole('option', { name })).toHaveCount(count)
    await page.keyboard.press('Escape')
    await app.closed()
  }
  await app.addTask('Plain', { due_date: await day(app, 0) })
  await app.addTask('Sweep', { due_date: await day(app, 0), recurrence: FLEX })
  await app.addTask('Later', { wait_until: await day(app, 5) })

  await app.open('/settings', 'Settings')
  await expect(page.getByRole('link', { name: 'Templates' })).toBeVisible()
  for (const name of ['Plan my day', 'Templates', 'Chores', 'Waiting tasks', 'Statistics']) {
    await expect(toggle(name)).toBeChecked()
    await toggle(name).uncheck()
  }
  // It says what stays.
  await expect(page.getByText('1 task still uses this, and keeps working.')).toHaveCount(2)
  await expect(page.getByRole('link', { name: 'Templates' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Add from a template' })).toHaveCount(0)
  await expect(page.getByText('Suggest planning my day')).toHaveCount(0)
  await app.saved((state) => state.user.settings).toMatchObject({ feature_plan: false, feature_templates: false, feature_chores: false, feature_waiting: false, feature_statistics: false })
  await expect(page.getByRole('link', { name: 'Statistics' })).toHaveCount(0)
  await expect(page.getByRole('spinbutton', { name: 'Daily goal' })).toHaveCount(0)

  // Not even after loading everything again.
  await app.open('/today', 'Today')
  await expect(page.getByRole('link', { name: 'Plan my day' })).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Good time for' })).toBeVisible()
  await inSearch('plan my', 'Plan my day', 0)
  await inSearch('template', 'Add from a template', 0)
  await page.keyboard.press('g')
  await page.keyboard.press('p')
  await expect(page).toHaveURL(/today/)
  let menu = await menuOf('Plain')
  await expect(menu.getByRole('button', { name: 'Move to…' })).toBeVisible()
  await expect(menu.getByRole('button', { name: 'Wait until…' })).toHaveCount(0)
  await page.keyboard.press('Escape')

  // What has it already can still be changed.
  await app.nameOf('Plain').click()
  await app.dialog.getByRole('button', { name: /^Date/ }).click()
  await page.getByLabel('Repeat').selectOption('FREQ=DAILY')
  await expect(page.getByLabel('Roughly')).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(app.dialog).toHaveCount(0)
  await app.nameOf('Sweep').click()
  await app.dialog.getByRole('button', { name: /^Date/ }).click()
  await expect(page.getByLabel('Roughly')).toBeChecked()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(app.dialog).toHaveCount(0)
  // Closing it goes back, which would stop the next page from opening.
  await expect(page).not.toHaveURL(/task=/)
  await app.open('/waiting', 'Waiting')
  menu = await menuOf('Later')
  await expect(menu.getByRole('button', { name: 'Wait until…' })).toBeVisible()
  await page.keyboard.press('Escape')

  // Words don't mean anything special then.
  await app.quickAdd('Mop every ~2 weeks')
  await app.savedTask('Mop').toMatchObject({ recurrence: 'FREQ=WEEKLY;INTERVAL=2' })

  await app.open('/settings', 'Settings')
  await toggle('Templates').check()
  await expect(page.getByRole('link', { name: 'Templates' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Add from a template' })).toBeVisible()
  await toggle('Waiting tasks').check()
  await app.open('/today', 'Today')
  menu = await menuOf('Plain')
  await expect(menu.getByRole('button', { name: 'Wait until…' })).toBeVisible()
})

test('without chores, only tasks that take turns already offer that', async ({ app, browser }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'list' })
  const bob = await joinProject(app, browser, project_id)
  const people = (await app.state()).members[project_id].map(({ id }) => id)
  await app.addTask('Once', { project_id })
  await app.addTask('Dishes', { project_id, due_date: await day(app, 0), recurrence: 'FREQ=DAILY', turns: people, assignee_id: people[0] })
  await app.api('PATCH', '/me', { settings: { feature_chores: false } })
  await app.open(`/project/${project_id}`, 'House')

  await app.nameOf('Once').click()
  await app.dialog.getByRole('button', { name: 'Assign' }).click()
  await expect(app.dialog.getByRole('button', { name: 'Bob' })).toBeVisible()
  await expect(app.dialog.getByRole('button', { name: 'Take turns…' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(app.dialog).toHaveCount(0)
  await app.nameOf('Dishes').click()
  await app.dialog.getByRole('button', { name: /^Turn/ }).click()
  await expect(app.dialog.getByRole('button', { name: 'Stop taking turns' })).toBeVisible()

  // It's a choice of one person.
  await bob.open(`/project/${project_id}`, 'House')
  await bob.nameOf('Once').click()
  await bob.dialog.getByRole('button', { name: 'Assign' }).click()
  await expect(bob.dialog.getByRole('button', { name: 'Take turns…' })).toBeVisible()
  await bob.page.context().close()
})
