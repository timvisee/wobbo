import { expect, test } from './app'

for (const layout of ['list', 'board'])
  test(`scrolls past a long section in a ${layout}`, async ({ app }) => {
    test.setTimeout(200_000)
    const { page } = app
    const long = ' with a name that is a lot longer than the others, so that it needs more than one line in a list'
    const tasks = Array.from({ length: 700 }, (_, i) => ({ task: { content: `Task ${i}${i % 7 ? '' : long}` }, comments: [] }))
    const project_id = crypto.randomUUID()
    await app.api('POST', '/import', { projects: [{ id: project_id, inbox: false, name: 'Long', color: 'teal', layout, archived: false, sections: [], tasks }] })
    await app.api('PATCH', `/projects/${project_id}`, { view: { completed: true } })
    const today = await page.evaluate(() => new Date().toLocaleDateString('sv'))
    const { id } = await app.addTask('Done before', { project_id })
    await app.api('POST', `/tasks/${id}/complete`, { today })
    await app.api('PATCH', '/me', { settings: { completed_in: 'below' } })
    await app.open(`/project/${project_id}`, 'Long')
    await expect(page.getByText('Task 1', { exact: true })).toBeVisible()
    await page.mouse.move(500, 500)
    // A column of a board scrolls by itself.
    const position = () => page.locator(layout === 'board' ? '.column' : 'main').first().evaluate((main) => ({ top: main.scrollTop, height: main.scrollHeight, end: main.scrollHeight - main.clientHeight - main.scrollTop }))
    const start = await position()
    // As much as there is at first. Nothing moves away while getting there.
    let last = start
    for (let i = 0; i < 100 && last.end > 2; i++) {
      await page.mouse.wheel(0, 900)
      await page.waitForTimeout(40)
      const now = await position()
      expect(now.top).toBeGreaterThanOrEqual(last.top - 2)
      last = now
    }
    expect(Math.abs(last.height - start.height) / start.height).toBeLessThan(0.15)
    if (layout === 'board') await page.getByRole('button', { name: 'Done before', exact: true }).scrollIntoViewIfNeeded({ timeout: 20_000 })
    await expect(page.getByRole('button', { name: 'Done before', exact: true })).toBeInViewport({ timeout: 20_000 })
    // And it stays there.
    await page.waitForTimeout(500)
    expect((await position()).end).toBeLessThan(3)
    await page.mouse.wheel(0, -600)
    await page.waitForTimeout(300)
    await expect(page.getByText('Task 698', { exact: true })).toBeAttached()
  })

test('shows completed tasks in their section, or below everything', async ({ app }) => {
  const { page } = app
  const { id: project_id } = await app.api('POST', '/projects', { name: 'House', color: 'teal', layout: 'board' })
  const { id: section_id } = await app.api('POST', `/projects/${project_id}/sections`, { name: 'Garden' })
  await app.addTask('Rake leaves', { project_id, section_id })
  await app.addTask('Mow lawn', { project_id, section_id })
  await app.open(`/project/${project_id}`, 'House')
  await page.getByRole('button', { name: 'View', exact: true }).click()
  await page.getByLabel('Show completed tasks').check()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Complete Mow lawn' }).click()
  const section = page.locator('section', { has: page.getByRole('heading', { name: 'Garden' }) })
  const inside = section.getByRole('button', { name: 'Reopen Mow lawn' })
  await expect(inside).toBeVisible()
  // Below each other, and without a line at the end.
  const left = async (name: string) => (await section.getByText(name, { exact: true }).boundingBox())?.x ?? NaN
  await expect.poll(async () => Math.abs((await left('Mow lawn')) - (await left('Rake leaves')))).toBeLessThan(1.5)
  await inside.click()
  await expect(section.getByRole('button', { name: 'Complete Mow lawn' })).toBeVisible()
  await page.getByRole('button', { name: 'Complete Mow lawn' }).click()
  await expect(inside).toBeVisible()
  await page.getByRole('button', { name: /^View/ }).click()
  await page.getByRole('combobox', { name: 'Completed' }).selectOption('Below everything')
  await page.keyboard.press('Escape')
  await expect(inside).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Reopen Mow lawn' })).toBeVisible()
  await page.reload()
  await expect(page.getByPlaceholder('Find a completed task')).toBeVisible()
})
