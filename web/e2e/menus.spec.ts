import { day, expect, test } from './app'

test('a whole selection waits, for the day that was picked last', async ({ app }) => {
  const { page } = app
  for (const name of ['One', 'Two', 'Three', 'Four']) await app.addTask(name)
  await app.open('/inbox', 'Inbox')
  const waiting = () => app.saved((state) => state.tasks.filter((task) => task.wait_until).map((task) => `${task.content} ${task.wait_until}`).sort().join())
  for (const name of ['One', 'Two']) await app.nameOf(name).click({ modifiers: ['ControlOrMeta'] })
  await app.nameOf('One').click({ button: 'right' })
  await page.getByRole('button', { name: 'Wait until…' }).click()
  await expect(page.getByText('Hide 2 tasks until…')).toBeVisible()
  const [next, later] = [await day(app, 1), await day(app, 40)]
  // Another choice than the date that was typed.
  await page.getByLabel('Another day').fill(later)
  await page.getByRole('button', { name: /^Tomorrow/ }).click()
  await waiting().toBe(`One ${next},Two ${next}`)

  // With the keyboard it applies once, so one undo takes it back.
  await app.nameOf('Three').click({ button: 'right' })
  await page.getByRole('button', { name: 'Wait until…' }).click()
  await page.getByLabel('Another day').fill(later)
  await page.getByLabel('Another day').press('Enter')
  await waiting().toBe(`One ${next},Three ${later},Two ${next}`)
  await page.getByRole('button', { name: 'Undo' }).last().click()
  await waiting().toBe(`One ${next},Two ${next}`)
  await expect(app.row('Three')).toBeVisible()
})

test('finding a project puts the same name first, and Enter needs a name', async ({ app }) => {
  const { page } = app
  const home = await app.api('POST', '/projects', { name: 'Homework', color: 'red', layout: 'list' })
  const section = await app.api('POST', `/projects/${home.id}/sections`, { name: 'Maths' })
  await app.api('POST', '/projects', { name: 'Wórk', color: 'blue', layout: 'list' })
  await app.addTask('Move me', { project_id: home.id, section_id: section.id })
  await app.open(`/project/${home.id}`, 'Homework')
  const place = () => app.saved((state) => { const task = state.tasks.find(({ content }) => content === 'Move me')!; return `${state.projects.find(({ id }) => id === task.project_id)!.name} ${!!task.section_id}` })
  await app.nameOf('Move me').click({ button: 'right' })
  await page.getByRole('button', { name: 'Move to…' }).click()
  const find = page.getByLabel('Find a project')
  await find.press('Enter')
  await expect(find).toBeVisible()
  await place().toBe('Homework true')
  await find.fill('work')
  await find.press('Enter')
  await place().toBe('Wórk false')
})

test('deleting a section always asks, as completed tasks go along', async ({ app }) => {
  const { page } = app
  const home = await app.api('POST', '/projects', { name: 'Home', color: 'red', layout: 'list' })
  await app.api('POST', `/projects/${home.id}/sections`, { name: 'Kitchen' })
  await app.open(`/project/${home.id}`, 'Home')
  await page.getByRole('button', { name: 'Section actions' }).click()
  await page.getByRole('button', { name: /^Delete/ }).click()
  await expect(app.dialog.getByText('Completed tasks in it go to the trash.')).toBeVisible()
  await app.dialog.getByRole('button', { name: 'Delete section' }).click()
  await expect(page.getByRole('heading', { name: 'Kitchen' })).toHaveCount(0)
  await expect.poll(() => page.evaluate(() => document.activeElement !== document.body)).toBe(true)
})
