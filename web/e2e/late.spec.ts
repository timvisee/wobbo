// What happens when something changed, or went away, while someone was busy.
import { day, expect, newPerson, test, type App } from './app'

const project = async (app: App) => (await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })).id as string

test('a guest can still copy what they typed when the task is gone', async ({ app, browser }) => {
  const project_id = await project(app)
  const link = await app.api('POST', `/projects/${project_id}/links`, { name: 'Neighbors', view: true, change: true, done: false })
  const { id } = await app.addTask('Milk', { project_id })
  const { page: guest } = await newPerson(browser, app.url)
  await guest.goto(`${app.url}/shared/${link.token}`)
  await guest.getByRole('button', { name: 'Change Milk' }).click()
  const dialog = guest.getByRole('dialog', { name: 'Change task' })
  await dialog.getByLabel('Name').fill('Oat milk')
  await app.api('DELETE', `/tasks/${id}`)
  await expect(guest.getByText('Nothing on the list right now.')).toBeVisible()
  await expect(dialog.getByLabel('Name')).toHaveValue('Oat milk')
  await dialog.getByRole('button', { name: 'Save' }).click()
  const problem = guest.locator('.toast.error')
  await expect(problem).toContainText('Couldn’t save “Oat milk”')
  await expect(problem.getByRole('button', { name: 'Copy' })).toBeVisible()
  await expect(dialog).toHaveCount(0)
  await guest.context().close()
})

test('the box of what was sent leaves out what the server refused', async ({ app, browser }) => {
  const project_id = await project(app)
  const link = await app.api('POST', `/projects/${project_id}/links`, { name: 'Neighbors', add: true })
  const { page: guest } = await newPerson(browser, app.url, { serviceWorkers: 'block' })
  await guest.goto(`${app.url}/shared/${link.token}`)
  await guest.getByLabel('Task name').fill('Fix the fence')
  await guest.getByRole('button', { name: 'Send' }).click()
  await expect(guest.getByText('Sent, thank you!')).toBeVisible()
  await guest.route('**/api/shared/*/tasks', (route) => route.fulfill({ status: 400, headers: { 'x-wobbo': '1' }, contentType: 'application/json', body: '{"error":"Too many tasks"}' }))
  await guest.getByLabel('Task name').fill('Paint the door')
  await guest.getByRole('button', { name: 'Send' }).click()
  await expect(guest.locator('.toast.error')).toContainText('Paint the door')
  await expect(guest.locator('.thanks').getByText('Fix the fence')).toBeVisible()
  await expect(guest.locator('.thanks').getByText('Paint the door')).toHaveCount(0)
  await guest.context().close()
})

test('a new label can not replace one that is there', async ({ app }) => {
  const { page, dialog } = app
  await app.api('PUT', '/labels', { name: 'work', color: 'purple', favorite: true })
  await app.open('/inbox', 'Inbox')
  await page.getByLabel('New label').click()
  await dialog.getByLabel('Name').fill('work')
  await expect(dialog.getByText('You have a label with this name already.')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Create label' })).toBeDisabled()
  await page.keyboard.press('Enter')
  expect((await app.state()).labels).toContainEqual(expect.objectContaining({ name: 'work', color: 'purple', favorite: true }))
  await dialog.getByLabel('Name').fill('work2')
  await dialog.getByRole('button', { name: 'Create label' }).click()
  await app.saved((state) => state.labels.length).toBe(2)
})

test('a project for changing a template says so when the template is gone', async ({ app }) => {
  const { page } = app
  const template = crypto.randomUUID()
  await app.api('PUT', `/templates/${template}`, { name: 'Closing', data: { version: 1, kind: 'project', color: 'teal', layout: 'list', sections: [], tasks: [{ content: 'Invoices' }] } })
  await app.open('/settings/templates', 'Settings')
  await page.getByRole('button', { name: 'Edit Closing' }).click()
  await expect(page.getByText('You’re editing the template “Closing”.')).toBeVisible()
  await app.saved((state) => state.projects.length).toBe(2)
  await app.api('DELETE', `/templates/${template}`)
  await expect(page.getByText('The template that you were editing is gone.')).toBeVisible()
  await page.getByRole('button', { name: 'Keep the project' }).click()
  await expect(page.getByText('The template that you were editing is gone.')).toHaveCount(0)
  await expect(page.getByText('Invoices')).toBeVisible()
})

test('what someone looks for in completed tasks stays after opening one', async ({ app }) => {
  const { page } = app
  const today = await day(app, 0)
  for (const content of ['Buy milk', 'Call Zoë']) await app.api('POST', `/tasks/${(await app.addTask(content)).id}/complete`, { today })
  await app.open('/completed?find=milk', 'Completed')
  const field = page.getByLabel('Find a completed task')
  await expect(field).toHaveValue('milk')
  // Without accents, and in any order.
  await field.fill('zoe call')
  await page.getByText('Call Zoë').click()
  await expect(page.getByRole('dialog', { name: 'Completed task' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(field).toHaveValue('zoe call')
})

test('a notification opens a task that is not here yet', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  // As if this page was in the background, and heard nothing.
  await page.evaluate(() => {
    const original = window.fetch
    Object.assign(window, { open_again: () => (window.fetch = original) })
    window.fetch = () => Promise.reject(new TypeError('Failed to fetch'))
  })
  const { id } = await (await page.request.post(`${app.url}/api/tasks`, { data: { content: 'From someone else' } })).json()
  await page.evaluate((task) => {
    ;(window as any).open_again()
    navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { task } }))
  }, id)
  await expect(page.getByRole('dialog').getByLabel('Task name')).toHaveValue('From someone else')
})

test('a pasted list stays a list when continuing with it', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  // By way of another field, as that needs no permission.
  const description = app.dialog.getByLabel('Description')
  await description.fill('Milk\nEggs\nBread')
  await description.press('ControlOrMeta+a')
  await description.press('ControlOrMeta+x')
  await app.dialog.getByLabel('Task name').press('ControlOrMeta+v')
  const separate = app.dialog.getByText('These are 3 separate tasks')
  await expect(separate).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(separate).toBeVisible()
  await app.dialog.getByRole('button', { name: /^Add/ }).last().click()
  await app.saved((state) => state.tasks.map(({ content }) => content).sort()).toEqual(['Bread', 'Eggs', 'Milk'])
})
