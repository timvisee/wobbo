import { type App, day, expect, test } from './app'

async function remove(app: App, name: string) {
  const { id } = await app.api('POST', '/projects', { name, color: 'teal', layout: 'list' })
  await app.api('POST', `/projects/${id}/sections`, { name: 'Beds' })
  await app.addTask('Weeds', { project_id: id })
  await app.open(`/project/${id}`, name)
  await expect(app.row('Weeds')).toBeVisible()
  await app.page.getByRole('button', { name: 'Project actions' }).click()
  await app.page.getByRole('button', { name: 'Delete', exact: true }).click()
  await app.sure('Delete project')
  await expect(app.page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await expect(app.page.locator('aside').getByRole('link', { name })).toHaveCount(0)
  return id as string
}
const has = (app: App, id: string) => app.saved((state) => state.projects.some((project) => project.id === id))

test('a deleted project can be brought back for a moment', async ({ app }) => {
  const { page } = app
  const id = await remove(app, 'Garden')
  await app.undo()
  await expect(page.getByRole('heading', { name: 'Garden', level: 1 })).toBeVisible()
  await expect(app.row('Weeds')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Beds' })).toBeVisible()
  await page.reload()
  await expect(app.row('Weeds')).toBeVisible()
  await has(app, id).toBe(true)
})

test('a deleted project is gone once the message is', async ({ app }) => {
  const { page } = app
  const id = await remove(app, 'Garden')
  // Other changes don't wait for it, nor does it come back with them.
  await app.quickAdd('Something else')
  await app.savedTask('Something else').not.toBeNull()
  await expect(page.locator('aside').getByRole('link', { name: 'Garden' })).toHaveCount(0)
  await has(app, id).toBe(true)
  await page.getByRole('status').filter({ hasText: '“Garden” deleted' }).locator('.toast', { hasText: 'Garden' }).getByRole('button', { name: 'Dismiss' }).click()
  await has(app, id).toBe(false)
})

test('a deleted project is gone after closing the page', async ({ app }) => {
  const id = await remove(app, 'Garden')
  await app.page.goto(`${app.url}/healthz`)
  await expect.poll(() => app.state().then((state) => state.projects.some((project) => project.id === id))).toBe(false)
  await app.open('/today', 'Today')
  await expect(app.page.locator('aside').getByRole('link', { name: 'Garden' })).toHaveCount(0)
})

test('a deleted project does not get in the way after loading the page again', async ({ app }) => {
  const id = await remove(app, 'Garden')
  await app.page.reload()
  await has(app, id).toBe(false)
  // Changes by others are there without waiting for when it could have been undone.
  await app.addTask('From elsewhere', { due_date: await day(app, 0) })
  await expect(app.row('From elsewhere')).toBeVisible()
})
