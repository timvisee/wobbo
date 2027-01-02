import { day, expect, joinProject, newPerson, test } from './app'

test('saves a project as a template and uses it for another day', async ({ app }) => {
  const { page, dialog } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Paris', color: 'blue', layout: 'list' })
  const { id: section_id } = await app.api('POST', `/projects/${project_id}/sections`, { name: 'Clothes' })
  const [soon, later] = [await day(app, 3), await day(app, 10)]
  await app.addTask('Leave', { project_id, due_date: later })
  const { id: parent_id } = await app.addTask('Laundry', { project_id, section_id, due_date: soon, due_time: '09:00', labels: ['home'], priority: 2 })
  await app.addTask('Socks', { parent_id })
  const { id: done } = await app.addTask('Passport', { project_id })
  await app.api('POST', `/tasks/${done}/complete`, { today: soon })

  await app.open(`/project/${project_id}`, 'Paris')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Save as template…' }).click()
  await expect(dialog.getByText('1 week before')).toBeVisible()
  await expect(dialog.getByLabel('Dates count from')).toHaveValue(later)
  await dialog.getByLabel('Include a completed task').check()
  await dialog.getByLabel('Name').fill('City trip')
  await dialog.getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.templates[0]?.data.tasks.length).toBe(4)

  await page.getByRole('button', { name: 'New project', exact: true }).click()
  await dialog.getByRole('button', { name: 'Use a template…' }).click()
  await dialog.getByRole('button', { name: 'City trip' }).click()
  // The first day on which nothing is late.
  const when = dialog.getByRole('group', { name: 'When is it?' })
  await expect(when.locator('[aria-pressed=true], .other.current')).toHaveCount(1)
  await when.getByRole('button', { name: 'Tomorrow' }).click()
  await expect(when.getByRole('button', { name: 'Tomorrow' })).toHaveAttribute('aria-pressed', 'true')
  await expect(dialog.getByText('One task is due before today')).toBeVisible()
  await when.getByRole('button', { name: 'Another day' }).click()
  const far = await day(app, 40)
  // The calendar starts at the chosen day.
  const from = await day(app, 1)
  const months = Number(far.slice(5, 7)) - Number(from.slice(5, 7)) + (Number(far.slice(0, 4)) - Number(from.slice(0, 4))) * 12
  for (let i = months; i > 0; i--) await when.getByRole('button', { name: 'Next month' }).click()
  await when.locator('.grid button').nth(Number(far.slice(8)) - 1).click()
  await expect(when.locator('.grid')).toHaveCount(0)
  await expect(dialog.getByText('due before today')).toHaveCount(0)
  await dialog.getByLabel('Name').fill('Rome')
  await dialog.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'Rome', level: 1 })).toBeVisible()
  await expect(app.row('Passport')).toBeVisible()
  const rome = async () => {
    const state = await app.state()
    const project = state.projects.find(({ name }) => name === 'Rome')
    return state.tasks.filter((task) => task.project_id === project?.id)
  }
  await expect.poll(async () => (await rome()).length).toBe(4)
  const tasks = await rome()
  const laundry = tasks.find(({ content }) => content === 'Laundry')!
  expect(laundry).toMatchObject({ due_date: await day(app, 33), due_time: '09:00', labels: ['home'], priority: 2 })
  expect(tasks.find(({ content }) => content === 'Socks')!.parent_id).toBe(laundry.id)
  // Not the one of saving the template.
  await expect(page.getByText('“Rome” created')).toBeVisible()

  await app.undo()
  await expect.poll(async () => (await rome()).length).toBe(0)
  expect((await app.state()).projects.map(({ name }) => name)).not.toContain('Rome')
})

test('changes, renames and deletes a template', async ({ app }) => {
  const { page, dialog } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Closing', color: 'teal', layout: 'list' })
  await app.addTask('Send invoices', { project_id, due_date: await day(app, 4) })
  await app.open(`/project/${project_id}`, 'Closing')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Save as template…' }).click()
  await dialog.getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.templates.length).toBe(1)

  await app.open('/settings/templates', 'Settings')
  await page.getByRole('button', { name: 'Edit Closing' }).click()
  const banner = page.getByText('You’re editing the template “Closing”.')
  await expect(banner).toBeVisible()
  // Leaving and starting again goes on with the same one, also from where it's used.
  await app.open('/inbox', 'Inbox')
  await page.getByLabel('New project').click()
  await dialog.getByRole('button', { name: 'Use a template…' }).click()
  await dialog.getByRole('button', { name: /^Closing/ }).click()
  await dialog.getByRole('button', { name: 'Edit template' }).click()
  await expect(banner).toBeVisible()
  await app.saved((state) => state.projects.length).toBe(3)
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.getByLabel('Task name').fill('Pay taxes in 3 days')
  await page.getByLabel('Task name').press('Enter')
  await app.savedTask('Pay taxes').not.toBeNull()
  await page.getByRole('button', { name: 'Save template' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await app.saved((state) => state.templates.map(({ name, data }) => [name, data.tasks.map(({ content, day }) => [content, day])])).toEqual([['Closing', [['Send invoices', 0], ['Pay taxes', 3]]]])
  // The project was only there to change it.
  expect((await app.state()).projects.map(({ name }) => name).sort()).toEqual(['Closing', 'Inbox'])

  await page.getByLabel('Actions for Closing').click()
  await page.getByRole('button', { name: 'Rename' }).click()
  await dialog.getByLabel('Name').fill('Monthly closing')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await app.saved((state) => state.templates[0].name).toBe('Monthly closing')
  await page.getByLabel('Actions for Monthly closing').click()
  await page.getByRole('button', { name: 'Delete' }).click()
  await app.sure('Delete template')
  await app.saved((state) => state.templates.length).toBe(0)
  await app.undo()
  await app.saved((state) => state.templates.length).toBe(1)
})

test('saving a template without changes leaves it as it was', async ({ app, browser }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Chores', color: 'teal', layout: 'list' })
  const bob = await joinProject(app, browser, project_id)
  const turns = [(await app.state()).user.id, (await bob.state()).user.id]
  await bob.page.context().close()
  const data = { version: 1, kind: 'project', color: 'teal', layout: 'list', sections: [], tasks: [{ content: 'Bins', day: 0, recurrence: `FREQ=WEEKLY;BYDAY=${['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'][(new Date().getDay() + 3) % 7]}`, assignee_id: turns[1], turns }] }
  const id = crypto.randomUUID()
  await app.api('PUT', `/templates/${id}`, { name: 'Weekly', data })
  await app.open('/settings/templates', 'Settings')
  await page.getByRole('button', { name: 'Edit Weekly' }).click()
  await app.savedTask('Bins').not.toBeNull()
  // Also when something else changes.
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.getByLabel('Task name').fill('Sweep')
  await page.getByLabel('Task name').press('Enter')
  await app.savedTask('Sweep').not.toBeNull()
  await page.getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.templates[0].data.tasks).toEqual([data.tasks[0], { content: 'Sweep' }])
})

test('a task becomes a template, which is added to a project while offline', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.addTask('Make soup', { description: 'With onions' })
  await app.addTask('Buy onions', { parent_id: id })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Make soup').click()
  await dialog.getByLabel('Task actions').click()
  await dialog.getByRole('button', { name: 'Save as template…' }).click()
  await page.getByRole('dialog', { name: 'Save as template' }).getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.templates[0]?.data.kind).toBe('task')
  await page.keyboard.press('Escape')
  // Closing goes back in the history, which takes a moment.
  await expect(dialog).toHaveCount(0)
  await expect(page).toHaveURL(/\/inbox$/)

  await app.open('/settings/templates', 'Settings')
  await expect(page.getByLabel('Use Make soup')).toBeVisible()
  await page.context().setOffline(true)
  await page.getByLabel('Use Make soup').click()
  await expect(dialog.getByRole('group', { name: 'When is it?' })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Add 2 tasks' }).click()
  await expect(page.getByRole('heading', { name: 'Inbox', level: 1 })).toBeVisible()
  await expect(app.row('Make soup')).toHaveCount(2)
  await page.context().setOffline(false)
  await app.saved((state) => state.tasks.length).toBe(4)
  const { tasks } = await app.state()
  const copy = tasks.find((task) => task.content === 'Make soup' && task.id !== id)!
  expect(copy.description).toBe('With onions')
  expect(tasks.find(({ parent_id }) => parent_id === copy.id)!.content).toBe('Buy onions')
})

test('starts from an example', async ({ app }) => {
  const { page, dialog } = app
  await app.open('/settings/templates', 'Settings')
  await page.getByLabel('Use Weekly cleaning').click()
  await dialog.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'Weekly cleaning', level: 1 })).toBeVisible()
  await app.savedTask('Vacuum the floors').toMatchObject({ recurrence: 'FREQ=WEEKLY', due_date: await day(app, 0) })
})

test('templates are quick to find and use', async ({ app }) => {
  const { page, dialog } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Weekend trip', color: 'teal', layout: 'list' })
  await app.addTask('Charge the camera', { project_id })
  await app.open(`/project/${project_id}`, 'Weekend trip')
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Save as template…' }).click()
  await dialog.getByLabel('Name').fill('Short trip')
  await dialog.getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.templates.length).toBe(1)

  // Next to adding a task, also by what is in it.
  await page.getByRole('button', { name: 'Add from a template' }).first().click()
  await dialog.getByLabel('Find a template').fill('camera')
  await expect(dialog.getByRole('listitem')).toHaveCount(1)
  await page.keyboard.press('Enter')
  await dialog.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'Short trip' })).toBeVisible()
  await app.saved((state) => state.projects.length).toBe(3)

  // To this project, from its menu.
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Add from a template…' }).click()
  await dialog.getByRole('button', { name: /^Short trip/ }).click()
  await dialog.getByRole('button', { name: 'Add task' }).click()
  await app.saved((state) => state.tasks.length).toBe(3)

  // From the search, and while changing it.
  await page.keyboard.press('/')
  await page.getByLabel('Search', { exact: true }).last().fill('template short')
  await page.getByRole('option', { name: /Short trip/ }).click()
  await dialog.getByRole('button', { name: 'Edit template' }).click()
  await expect(page.getByText('You’re editing the template')).toBeVisible()
  await page.getByRole('button', { name: 'Add task' }).last().click()
  await page.getByLabel('Task name').fill('Pack snacks')
  await page.getByLabel('Task name').press('Enter')
  await app.savedTask('Pack snacks').not.toBeNull()
  await page.getByRole('button', { name: 'Use template' }).click()
  await expect(dialog.getByText('Pack snacks')).toBeVisible()
  await dialog.getByRole('button', { name: 'Create project' }).click()
  await app.saved((state) => state.templates[0].data.tasks.length).toBe(2)
  await app.saved((state) => state.projects.map(({ name }) => name).filter((name) => name.includes('(template)'))).toEqual([])
})

test('settings can be found in the search', async ({ app }) => {
  const { page } = app
  const search = async (text: string, name: RegExp) => {
    await page.keyboard.press('/')
    await page.getByLabel('Search', { exact: true }).last().fill(text)
    await page.getByRole('option', { name }).click()
  }
  await app.open('/inbox', 'Inbox')
  await search('settings/templates', /^Templates/)
  await expect(page).toHaveURL(/\/settings\/templates$/)
  await search('webhooks', /^API/)
  await expect(page).toHaveURL(/\/settings\/api$/)
})

test('a template that is being changed stays out of the way on other devices', async ({ app, browser }) => {
  const { page } = app
  const data = { version: 1, kind: 'project', color: 'teal', layout: 'list', sections: [], tasks: [{ content: 'Pack bags', day: 0 }] }
  await app.api('PUT', `/templates/${crypto.randomUUID()}`, { name: 'Trip', data })
  await app.open('/settings/templates', 'Settings')
  await page.getByRole('button', { name: 'Edit Trip' }).click()
  await expect(page.getByText('You’re editing the template “Trip”.')).toBeVisible()
  await app.savedTask('Pack bags').not.toBeNull()

  const phone = await newPerson(browser, app.url, { viewport: { width: 390, height: 780 } })
  await phone.page.goto(app.url)
  await phone.signIn()
  await phone.open('/today', 'Today')
  await expect(phone.row('Pack bags')).toHaveCount(0)
  await phone.open('/settings/templates', 'Settings')
  await phone.page.getByRole('button', { name: 'Edit Trip' }).click()
  await expect(phone.page.getByText('You’re editing the template “Trip”.')).toBeVisible()
  expect((await app.state()).projects).toHaveLength(2)
  // All buttons fit.
  const cancel = (await phone.page.locator('main').getByRole('button', { name: 'Cancel' }).boundingBox())!
  expect(cancel.x + cancel.width).toBeLessThanOrEqual(390)
  await phone.page.getByRole('button', { name: 'Save template' }).click()
  await app.saved((state) => state.projects.length).toBe(1)

  // Keeping it there makes it a normal project here.
  await expect(page.getByRole('link', { name: 'Trip (template)' })).toHaveCount(0)
  await app.open('/settings/templates', 'Settings')
  await page.getByRole('button', { name: 'Edit Trip' }).click()
  await app.savedTask('Pack bags').not.toBeNull()
  const { templates, projects } = await app.state() as unknown as { templates: { id: string }[]; projects: { id: string; is_inbox: boolean }[] }
  await app.api('DELETE', `/templates/${templates[0].id}`)
  await phone.open(`/project/${projects.find(({ is_inbox }) => !is_inbox)!.id}`, 'Trip (template)')
  await phone.page.getByRole('button', { name: 'Keep the project' }).click()
  await app.saved((state) => (state.projects as unknown as { editing?: object }[]).some(({ editing }) => editing)).toBe(false)
  await expect(page.getByText('The template that you were editing is gone.')).toHaveCount(0)
  await app.open('/today', 'Today')
  await expect(app.row('Pack bags')).toBeVisible()
  await phone.page.context().close()
})
