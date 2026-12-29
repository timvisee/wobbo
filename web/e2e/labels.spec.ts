import { expect, test } from './app'

test('labels get a color, another name, and are deleted after asking', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('One', { labels: ['work', 'home'] })
  await app.addTask('Two', { labels: ['work'] })
  await app.open('/label/work', '@work')
  await page.getByLabel('Edit label').click()
  await dialog.getByLabel('Name').fill('big job')
  await dialog.getByLabel('red').check()
  await dialog.getByLabel('Show in favorites').check()
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('heading', { name: '@big-job' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Favorites' })).toBeVisible()
  await app.saved((state) => state.labels.find((label) => label.name === 'big-job')).toMatchObject({ color: 'red' })
  expect((await app.state()).tasks.filter((task) => task.labels.includes('big-job'))).toHaveLength(2)

  await app.open('/settings/labels', 'Settings')
  let question = ''
  page.once('dialog', (asked) => { question = asked.message(); void asked.dismiss() })
  await page.getByLabel('Delete label big-job').click()
  await expect.poll(() => question).toContain('2 tasks')
  expect((await app.task('Two'))!.labels).toEqual(['big-job'])
  page.once('dialog', (asked) => asked.accept())
  await page.getByLabel('Delete label big-job').click()
  await app.savedTask('Two').toMatchObject({ labels: [] })
  expect((await app.task('One'))!.labels).toEqual(['home'])
})

test('creates a label', async ({ app }) => {
  await app.addTask('One', { labels: ['work'] })
  await app.page.getByLabel('New label').click()
  await app.dialog.getByLabel('Name').fill('Later')
  await app.dialog.getByLabel('purple').check()
  await app.dialog.getByRole('button', { name: 'Create label' }).click()
  await expect(app.page.getByRole('link', { name: 'Later' })).toBeVisible()
  await app.saved((state) => state.labels).toContainEqual(expect.objectContaining({ name: 'Later', color: 'purple' }))
})
