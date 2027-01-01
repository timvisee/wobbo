// What people do at the same time shouldn't get lost, and what they undo should be
// what they did.
import { day, expect, joinProject, newPerson, test } from './app'

test('only opening a field doesn’t take back what someone else changes', async ({ app }) => {
  const { id } = await app.addTask('Buy milk', { description: 'Two bottles' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Buy milk').click()
  const name = app.dialog.getByLabel('Task name')
  await name.click()
  await app.api('PATCH', `/tasks/${id}`, { content: 'Buy oat milk', description: 'One bottle' })
  await expect(app.row('Buy oat milk')).toBeVisible()
  await name.blur()
  await expect(name).toHaveValue('Buy oat milk')
  await app.page.keyboard.press('Escape')
  await app.page.waitForTimeout(400)
  expect(await app.task('Buy oat milk')).toMatchObject({ description: 'One bottle' })
})

test('undo only takes back what was changed', async ({ app, browser }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  const bob = await joinProject(app, browser, project_id)
  const { user } = await bob.state()
  await bob.page.context().close()
  const ids = []
  for (const content of ['Dust', 'Mop']) ids.push((await app.addTask(content, { project_id })).id)
  await app.open(`/project/${project_id}`, 'Home')
  await app.nameOf('Dust').click({ modifiers: ['ControlOrMeta'] })
  await app.nameOf('Mop').click({ modifiers: ['ControlOrMeta'] })
  await app.row('Mop').click({ button: 'right' })
  await page.getByRole('button', { name: 'Assign to…' }).click()
  await page.getByRole('button', { name: 'Bob' }).click()
  await app.saved((state) => state.tasks.map(({ assignee_id }) => assignee_id)).toEqual([user.id, user.id])
  await app.api('PATCH', `/tasks/${ids[0]}`, { priority: 1 })
  await app.undo()
  await app.saved((state) => state.tasks.map(({ assignee_id }) => assignee_id)).toEqual([null, null])
  expect(await app.task('Dust')).toMatchObject({ priority: 1 })
})

test('moving to another project can be undone completely', async ({ app, browser }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  const bob = await joinProject(app, browser, project_id)
  const { user } = await bob.state()
  await bob.page.context().close()
  const { id } = await app.addTask('Clean', { project_id, assignee_id: user.id })
  await app.addTask('Windows', { parent_id: id, assignee_id: user.id })
  await app.addTask('Relax', { project_id, waits_for: id })
  await app.open(`/project/${project_id}`, 'Home')
  await app.row('Clean').first().click({ button: 'right' })
  await page.getByRole('button', { name: 'Move to…' }).click()
  await page.getByRole('button', { name: 'Garden', exact: true }).click()
  await expect(page.getByText('Task moved to Garden')).toBeVisible()
  await expect.poll(async () => (await app.task('Windows'))?.assignee_id).toBeNull()
  await app.undo()
  await expect.poll(async () => (await app.task('Windows'))?.assignee_id).toBe(user.id)
  expect(await app.task('Clean')).toMatchObject({ project_id, assignee_id: user.id })
  await expect.poll(async () => (await app.task('Relax'))?.waits_for).toBe(id)
})

test('a comment that isn’t sent stays a draft', async ({ app }) => {
  await app.addTask('Plan party')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Plan party').click()
  const comment = app.dialog.getByLabel('Comment', { exact: true })
  await comment.fill('Not sure yet')
  await app.page.keyboard.press('Escape')
  await expect(app.page.getByText('Your comment isn’t sent yet')).toBeVisible()
  await app.page.getByRole('button', { name: 'Open' }).last().click()
  await expect(comment).toHaveValue('Not sure yet')
  expect(await app.task('Plan party')).toMatchObject({ comment_count: 0 })
  await comment.press('Enter')
  await app.saved((state) => state.tasks[0].comment_count).toBe(1)
  // Goes on with the next one.
  await expect(comment).toBeFocused()
  await expect(comment).toHaveValue('')
})

test('a comment isn’t sent by itself when the task is completed', async ({ app }) => {
  const { id } = await app.addTask('Plan party')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Plan party').click()
  const comment = app.dialog.getByLabel('Comment', { exact: true })
  await comment.fill('I think it is')
  // Somewhere else.
  await app.api('POST', `/tasks/${id}/complete`, { today: '2026-01-01' })
  const message = app.page.getByText('Your comment on “Plan party” isn’t sent yet')
  await expect(message).toBeVisible()
  await expect(app.dialog).toHaveCount(0)
  expect(await app.api('GET', `/tasks/${id}/comments`)).toHaveLength(0)
  await app.page.getByRole('button', { name: 'Send', exact: true }).click()
  await expect.poll(async () => (await app.api('GET', `/tasks/${id}/comments`)).length).toBe(1)
  // It can be opened again.
  await app.page.goto(`${app.url}/completed`)
  await app.page.getByText('Plan party').first().click()
  await expect(app.dialog.getByText('I think it is')).toBeVisible()
})

test('undoing a move of tasks that wait for each other brings back both', async ({ app }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'Trip', color: 'teal', layout: 'list' })
  const { id: waiter } = await app.addTask('Waiter')
  const { id: blocker } = await app.addTask('Blocker')
  await app.api('PATCH', `/tasks/${waiter}`, { waits_for: blocker })
  await app.open('/inbox', 'Inbox')
  const inbox = (await app.task('Blocker'))!.project_id
  await page.getByRole('button', { name: '1 waiting', exact: true }).first().click()
  // By ID, as the one that waits shows the name of the other as well.
  for (const id of [waiter, blocker]) await page.locator(`main [data-task="${id}"] [data-open]`).click({ modifiers: ['ControlOrMeta'] })
  await page.locator(`main [data-task="${blocker}"]`).click({ button: 'right' })
  await page.getByRole('button', { name: 'Move to…' }).click()
  await page.getByRole('button', { name: 'Trip' }).last().click()
  await expect.poll(async () => (await app.task('Waiter'))?.project_id).toBe(project_id)
  await app.undo()
  await expect.poll(async () => (await app.task('Waiter'))?.waits_for).toBe(blocker)
  expect(await app.task('Waiter')).toMatchObject({ project_id: inbox })
  expect(await app.task('Blocker')).toMatchObject({ project_id: inbox })
})

test('a guest with two tabs keeps the changes of both while offline', async ({ app, browser }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'All', view: true, add: true })
  const guest = await newPerson(browser, app.url)
  const context = guest.page.context()
  const second = await context.newPage()
  const pages = [guest.page, second]
  for (const page of pages) {
    await page.goto(`${app.url}/shared/${link.token}`)
    await expect(page.getByRole('heading', { name: 'Groceries' })).toBeVisible()
  }
  await context.setOffline(true)
  for (const [i, name] of ['Milk', 'Bread'].entries()) {
    await pages[i].getByLabel('Task name').fill(name)
    await pages[i].getByRole('button', { name: 'Add', exact: true }).click()
    await expect(pages[i].getByText(name, { exact: true }).first()).toBeVisible()
  }
  // The second one is closed before there is a connection again.
  await second.close()
  await context.setOffline(false)
  await expect.poll(async () => (await app.state()).tasks.map(({ content }) => content).sort(), { timeout: 20_000 }).toEqual(['Bread', 'Milk'])
  await context.close()
})

test('a misclick on a date can be undone', async ({ app }) => {
  const today = await day(app, 0)
  await app.addTask('Call mom', { due_date: today })
  await app.open('/today', /^Today/)
  await app.row('Call mom').click({ button: 'right' })
  await app.page.getByRole('group', { name: 'Date' }).getByRole('button', { name: /Tomorrow/ }).click()
  await expect(app.row('Call mom')).toHaveCount(0)
  await app.undo()
  await expect(app.row('Call mom')).toBeVisible()
})
