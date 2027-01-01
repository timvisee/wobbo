// Going on with the keyboard, and doing things to several tasks at once.
import { day, expect, test, type App } from './app'

const inOrder = (app: App, project_id: string) => app.saved((state) => state.tasks.filter((task) => task.project_id === project_id && !task.parent_id).toSorted((a, b) => a.position - b.position).map(({ content }) => content).join())
const project = async (app: App, ...tasks: string[]) => {
  const { id } = await app.api('POST', '/projects', { name: 'Work', color: 'blue', layout: 'list' })
  for (const content of tasks) await app.addTask(content, { project_id: id })
  return id as string
}
const focused = (app: App) => expect.poll(() => app.page.evaluate(() => document.activeElement?.closest('[data-task]')?.querySelector('.content')?.textContent ?? document.activeElement?.tagName))

test('keys are for the open task after changing its name, also while planning', async ({ app }) => {
  const { page, dialog } = app
  const today = await day(app, 0)
  await app.addTask('Report', { due_date: await day(app, -1) })
  await app.open('/plan', /^(Good|Still)/)
  await page.keyboard.press('o')
  await dialog.getByLabel('Task name').fill('Long report')
  await page.keyboard.press('Enter')
  await app.savedTask('Long report').toMatchObject({ priority: 4 })
  await page.keyboard.press('1')
  await app.savedTask('Long report').toMatchObject({ priority: 1, due_date: await day(app, -1) })
  // Nor is it for the page after a click next to the fields.
  await dialog.locator('.head').click({ position: { x: 200, y: 3 } })
  await page.keyboard.press('2')
  await app.savedTask('Long report').toMatchObject({ priority: 2, due_date: await day(app, -1) })
  await page.keyboard.press('q')
  await expect(dialog).toHaveCount(1)
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await page.keyboard.press('1')
  await app.savedTask('Long report').toMatchObject({ due_date: today })
})

test('what is picked wins over what was typed', async ({ app }) => {
  const { page, dialog } = app
  const work = await project(app)
  const { id: home } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'list' })
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const name = dialog.getByLabel('Task name')
  await name.fill('Call Bob #Work @phone @later')
  await dialog.getByRole('button', { name: 'Project: Work' }).click()
  await dialog.locator('.menu').getByRole('button', { name: 'Home' }).click()
  await expect(dialog.getByRole('button', { name: 'Project: Home' })).toBeVisible()
  await dialog.getByRole('button', { name: /^Labels/ }).click()
  await dialog.locator('.menu').getByRole('button', { name: 'phone' }).click()
  await page.keyboard.press('Escape')
  await name.press('Enter')
  await app.savedTask('Call Bob').toMatchObject({ project_id: home, labels: ['later'] })
  // Typing another one after that means it.
  await name.fill('Call Eve #Work')
  await name.press('Enter')
  await app.savedTask('Call Eve').toMatchObject({ project_id: work })
})

test('undo takes back all steps of picking a date for several tasks', async ({ app }) => {
  const { page } = app
  const [late, tomorrow] = [await day(app, -2), await day(app, 1)]
  for (const content of ['One', 'Two']) await app.addTask(content, { due_date: late })
  await app.open('/inbox', 'Inbox')
  for (const content of ['One', 'Two']) await app.nameOf(content).click({ modifiers: ['ControlOrMeta'] })
  await page.getByRole('toolbar').getByLabel('Date').click()
  await page.locator('[popover] input[type=time]').fill('09:30')
  await page.locator('[popover] .shortcuts').getByText('Tomorrow').click()
  for (const content of ['One', 'Two']) await app.savedTask(content).toMatchObject({ due_date: tomorrow, due_time: '09:30' })
  await expect(page.locator('.toast')).toHaveCount(1)
  await app.undo()
  for (const content of ['One', 'Two']) await app.savedTask(content).toMatchObject({ due_date: late, due_time: null })
  // The same for what is overdue.
  await app.open('/today', 'Today')
  await page.getByRole('button', { name: 'Other day' }).click()
  await page.locator('[popover] input[type=time]').fill('10:00')
  await page.keyboard.press('Escape')
  const today = await day(app, 0)
  for (const content of ['One', 'Two']) await app.savedTask(content).toMatchObject({ due_time: '10:00' })
  expect([late, today]).toContain((await app.task('One'))!.due_date)
  await expect(page.locator('.toast')).toHaveCount(1)
  await app.undo()
  await app.savedTask('One').toMatchObject({ due_date: late, due_time: null })
})

test('a long project name leaves room for the task', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 375, height: 700 })
  const { id } = await app.api('POST', '/projects', { name: 'Renovation of the house and the garden 2027', color: 'teal', layout: 'list' })
  const { id: task } = await app.addTask('Order new tiles for the bathroom', { project_id: id })
  await app.addTask('Order paint', { project_id: id })
  await app.api('POST', `/tasks/${task}/complete`, { today: await day(app, 0) })
  await app.open('/completed', 'Completed')
  expect((await page.locator('[data-completed] .open').boundingBox())!.width).toBeGreaterThan(130)
  await page.getByRole('button', { name: 'Search' }).last().click()
  await page.getByRole('combobox').fill('paint')
  expect((await page.getByRole('option', { name: /Order paint/ }).locator('.grow').boundingBox())!.width).toBeGreaterThan(130)
})

test('the keyboard goes on at the next task', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  const id = await project(app)
  const { id: parent_id } = await app.addTask('Trip', { project_id: id })
  for (const content of ['Book', 'Pack']) await app.addTask(content, { parent_id })
  for (const content of ['Next', 'Last']) await app.addTask(content, { project_id: id })
  await app.open(`/project/${id}`, 'Work')
  // At first it shows what the device had, which can be from before the last ones.
  await expect(app.row('Last')).toBeVisible()
  await app.nameOf('Trip').focus()
  await page.keyboard.press('e')
  await focused(app).toBe('Next')
  await page.keyboard.press('Delete')
  await focused(app).toBe('Last')
  // Also when another date or priority moves it.
  for (const content of ['A', 'B', 'C']) await app.addTask(content, { due_date: today })
  await app.open('/today', 'Today')
  await expect(app.row('C')).toBeVisible()
  await app.nameOf('A').focus()
  await page.keyboard.press('d')
  await page.getByLabel('Type a date').fill('tomorrow')
  await page.keyboard.press('Enter')
  await expect(app.row('A')).toHaveCount(0)
  await focused(app).toBe('B')
  await app.nameOf('C').focus()
  await page.keyboard.press('1')
  await expect(app.page.locator('main .task .content').first()).toHaveText('C')
  await focused(app).toBe('C')
})

test('a pasted list goes above the task where it was asked', async ({ app }) => {
  const { page } = app
  const id = await project(app, 'First', 'Last')
  await app.open(`/project/${id}`, 'Work')
  await app.row('Last').click({ button: 'right' })
  await page.getByRole('button', { name: 'Add task above' }).click()
  await page.getByLabel('Task name').evaluate((element: HTMLTextAreaElement) => {
    const data = new DataTransfer()
    data.setData('text/plain', 'a\nb\nc')
    element.dispatchEvent(Object.defineProperty(new ClipboardEvent('paste', { bubbles: true, cancelable: true }), 'clipboardData', { value: data }))
    element.value = 'a\nb\nc'
    element.dispatchEvent(new InputEvent('input', { bubbles: true }))
  })
  await page.getByRole('button', { name: 'Add 3 tasks' }).click()
  await inOrder(app, id).toBe('First,a,b,c,Last')
})

test('a range is between the rows that were clicked', async ({ app }) => {
  const id = await project(app)
  for (const [content, labels] of [['T1', ['a', 'b']], ['T2', ['a']], ['T3', ['b']], ['T4', ['b']]] as const) await app.addTask(content, { project_id: id, labels, priority: content === 'T3' ? 1 : 4 })
  await app.api('PATCH', `/projects/${id}`, { view: { group: 'label', sort: 'priority' } })
  await app.open(`/project/${id}`, 'Work')
  const rows = app.page.locator('main .task .content')
  await expect.poll(() => rows.allTextContents()).toEqual(['T1', 'T2', 'T3', 'T1', 'T4'])
  const names = app.page.locator('main [data-open]')
  await names.nth(2).click({ modifiers: ['ControlOrMeta'] })
  await names.nth(3).click({ modifiers: ['Shift'] })
  await expect(app.page.getByRole('toolbar').getByRole('status')).toHaveText('2 selected')
  await expect(rows.nth(1).locator('xpath=ancestor::*[contains(@class,"selected")]')).toHaveCount(0)
})

test('tasks that wait keep their place when others are moved', async ({ app }) => {
  const { page } = app
  const id = await project(app, 'One', 'Waits', 'Two', 'Three')
  const waits = (await app.task('Waits'))!
  await app.api('PATCH', `/tasks/${waits.id}`, { wait_until: await day(app, 2) })
  await app.open(`/project/${id}`, 'Work')
  await expect(app.row('Waits')).toHaveCount(0)
  await app.nameOf('Three').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await inOrder(app, id).toBe('One,Waits,Three,Two')
})
