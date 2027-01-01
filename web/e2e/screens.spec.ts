// Forms and switches show what is saved, also when that fails.
import { day, expect, test } from './app'

test('continues at the page of a link after signing in', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('From a link')
  await page.context().clearCookies()
  await page.goto(`${app.url}/inbox?task=${id}`)
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible()
  await app.signIn()
  await expect(page.getByRole('dialog').getByLabel('Task name')).toHaveValue('From a link')
})

test('a guest link that could not be turned off still looks turned on', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Neighbors', view: true })
  await app.open(`/project/${id}`, 'Groceries')
  await page.getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('button', { name: 'Guest links' }).click()
  const works = page.getByRole('switch', { name: 'Neighbors works' })
  await expect(works).toBeChecked()
  // Someone else deleted it meanwhile.
  await app.api('DELETE', `/links/${link.id}`)
  await works.click()
  await expect(page.locator('.toast.error')).toBeVisible()
  await expect(works).toBeChecked()
})

test('finds completed tasks by their description', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Plumber', { description: 'About the leaking tap' })
  await app.api('POST', `/tasks/${id}/complete`, { today: await day(app, 0) })
  await app.open('/completed', 'Completed')
  await page.getByLabel('Find a completed task').fill('leaking')
  await page.waitForTimeout(600)
  await expect(page.getByText('Plumber')).toBeVisible()
  await page.getByLabel('Find a completed task').fill('nothing like it')
  await expect(page.getByText('Nothing found')).toBeVisible()
})

test('creating a key twice by clicking twice makes one', async ({ app }) => {
  const { page } = app
  await app.open('/settings/api', 'Settings')
  await page.getByRole('button', { name: 'New key' }).click()
  await page.getByLabel('Name', { exact: true }).fill('Script')
  await page.getByRole('button', { name: 'Create key' }).dblclick()
  await expect(page.getByText(/won.t be shown again/)).toBeVisible()
  await page.waitForTimeout(500)
  expect(await app.api('GET', '/me/keys')).toHaveLength(1)
})
