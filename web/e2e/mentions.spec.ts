import { expect, joinProject, test } from './app'

test('a task waits for another by typing it', async ({ app }) => {
  const { page } = app
  await app.addTask('Buy paint')
  await app.addTask('Bake bread')
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const name = page.getByLabel('Task name').last()
  await name.pressSequentially('Paint the wall wait until')
  const list = page.getByRole('listbox', { name: 'Suggestions' })
  await expect(list.getByRole('option')).toHaveText([/Tomorrow/, /Next week/, 'Pick a date…', /Buy paint/, /Bake bread/])
  await page.screenshot({ path: 'test-results/wait-until.png' })
  await name.pressSequentially(' buy')
  await expect(list.getByRole('option')).toHaveText([/Buy paint/])
  await page.keyboard.press('Enter')
  await expect(name).toHaveValue('Paint the wall wait until &Buy paint ')
  await expect(list).toHaveCount(0)
  await page.screenshot({ path: 'test-results/wait-until-picked.png' })
  await page.keyboard.press('Enter')
  await expect(page.getByText('hidden until “Buy paint” is done')).toBeVisible()
  const paint = (await app.task('Buy paint'))!
  await app.savedTask('Paint the wall').toMatchObject({ waits_for: paint.id, due_date: null })

  await name.pressSequentially('Varnish wait until ')
  await list.getByRole('option', { name: /Tomorrow/ }).click()
  await page.keyboard.press('Enter')
  await app.savedTask('Varnish').toMatchObject({ waits_for: null, wait_until: expect.any(String) })
})

test('a day to wait for can be picked', async ({ app }) => {
  const { page } = app
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const name = page.getByLabel('Task name').last()
  await name.pressSequentially('Sow wait until ')
  // What the calendar of the browser does.
  await page.locator('input.picker').evaluate((input: HTMLInputElement) => { input.value = '2099-03-04'; input.dispatchEvent(new Event('change', { bubbles: true })) })
  await expect(name).toHaveValue('Sow wait until mar 4 2099 ')
  await page.keyboard.press('Enter')
  await app.savedTask('Sow').toMatchObject({ wait_until: '2099-03-04' })
})

test('mentions other tasks in names, descriptions and comments', async ({ app }) => {
  const { page, dialog } = app
  const garden = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  await app.addTask('Buy *green* paint', { project_id: garden.id })
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const name = page.getByLabel('Task name').last()
  await name.pressSequentially('Salt & pepper, ask Sam about &gre')
  await expect(page.getByRole('option')).toHaveText([/Buy green paint\s*Garden/])
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  const title = 'Salt & pepper, ask Sam about Buy green paint'
  const other = (await app.task('Buy *green* paint'))!
  const link = (name: string) => `[${name}](${app.url}/today?task=${other.id})`
  await app.savedTask(`Salt & pepper, ask Sam about ${link('Buy green paint')}`).toMatchObject({ waits_for: null, description: '' })

  await page.keyboard.press('Escape')
  const row = page.locator('main [data-task]').filter({ hasText: title })
  await expect(row.getByRole('link', { name: 'Buy green paint' })).toBeVisible()
  await page.screenshot({ path: 'test-results/pill.png' })
  await row.getByText('Salt & pepper').click({ position: { x: 8, y: 8 } })
  const comment = dialog.getByLabel('Comment', { exact: true })
  await comment.pressSequentially('First &buy')
  const list = page.getByRole('listbox', { name: 'Tasks' })
  await expect(list.getByRole('option')).toHaveCount(1)
  await page.screenshot({ path: 'test-results/mention.png' })
  await page.keyboard.press('Enter')
  await comment.pressSequentially('please')
  await page.keyboard.press('Enter')
  await expect(dialog.locator('.comment').getByRole('link', { name: 'Buy green paint' })).toBeVisible()
  // It goes by the name that it has now, and opens right here.
  await app.api('PATCH', `/tasks/${other.id}`, { content: 'Buy blue paint' })
  const title2 = dialog.locator('.title')
  await expect(title2.getByRole('link', { name: 'Buy blue paint' })).toBeVisible()
  await page.screenshot({ path: 'test-results/pill-detail.png' })
  const field = dialog.getByLabel('Task name').first()
  await expect(field).toHaveValue('Salt & pepper, ask Sam about &Buy blue paint')
  // Changing the rest of the name keeps the link.
  await field.focus()
  await field.press('End')
  await field.pressSequentially(' **soon** p1')
  await page.screenshot({ path: 'test-results/pill-editing.png' })
  await field.press('Enter')
  await app.savedTask(`Salt & pepper, ask Sam about ${link('Buy blue paint')} **soon**`).toMatchObject({ priority: 1, description: '' })
  await expect(title2.locator('strong')).toHaveText('soon')
  await title2.getByRole('link', { name: 'Buy blue paint' }).click()
  await expect(field).toHaveValue('Buy blue paint')
})

test('the arrow keys go between the name and the description', async ({ app }) => {
  const { page, dialog } = app
  for (const description of ['', 'One\nTwo']) {
    const content = `Task ${description.length}`
    await app.addTask(content, { description })
    await app.open('/inbox', 'Inbox')
    await page.locator('main').getByText(content, { exact: true }).click()
    const name = dialog.getByLabel('Task name').first(), about = dialog.locator('textarea.description')
    await name.click()
    await page.keyboard.press('End')
    await page.keyboard.type('!')
    await page.keyboard.press('ArrowDown')
    await expect(about).toBeFocused()
    await page.keyboard.type('Zero ')
    await app.savedTask(`${content}!`).not.toBeNull()
    if (description) {
      // Within the text first.
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press('ArrowUp')
      await expect(about).toBeFocused()
    }
    await page.keyboard.press('ArrowUp')
    await expect(name).toBeFocused()
    await app.savedTask(`${content}!`).toMatchObject({ description: `Zero ${description}`.trim() })
    await page.keyboard.type('?')
    await page.keyboard.press('Enter')
    await app.savedTask(`${content}!?`).not.toBeNull()
  }
})

test('sections can be archived', async ({ app }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  const { id } = await app.api('POST', `/projects/${project.id}/sections`, { name: 'Summer' })
  await app.api('POST', `/projects/${project.id}/sections`, { name: 'Winter' })
  await app.quickAdd('Plan')
  await app.api('POST', '/tasks', { content: 'Mow', project_id: project.id, section_id: id, due_date: await page.evaluate(() => new Date().toLocaleDateString('sv')) })
  await app.open(`/project/${project.id}`, 'Garden')
  await page.locator(`[data-section="${id}"]`).getByLabel('Section actions').click()
  await page.getByRole('button', { name: 'Archive', exact: true }).click()
  await expect(page.locator('main').getByText('Mow')).toHaveCount(0)
  await app.saved((state) => (state.sections.find((section) => section.id === id) as { archived?: boolean }).archived).toBe(true)
  await app.open('/today', 'Today')
  await expect(page.locator('main').getByText('Mow')).toHaveCount(0)

  await app.open(`/project/${project.id}`, 'Garden')
  await page.getByRole('button', { name: 'Show archived sections (1)' }).click()
  await expect(page.locator('main').getByText('Mow')).toBeVisible()
  await page.screenshot({ path: 'test-results/archived-sections.png' })
  await page.getByRole('button', { name: 'Unarchive Summer' }).click()
  await expect(page.locator(`[data-section="${id}"]`)).toBeVisible()
  await app.open('/today', 'Today')
  await expect(page.locator('main').getByText('Mow')).toBeVisible()
})

test('a shared project can have another name for one person, or for everyone', async ({ app, browser }) => {
  const { page, dialog } = app
  const project = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  const bob = await joinProject(app, browser, project.id)
  const edit = async (who: typeof app) => {
    await who.open(`/project/${project.id}`, /./)
    await who.page.getByLabel('Project actions').click()
    await who.page.getByRole('button', { name: 'Edit', exact: true }).click()
  }
  await edit(bob)
  await expect(bob.dialog.getByText('Only you see this name and color.')).toBeVisible()
  await expect(bob.dialog.getByRole('radio', { name: 'For everyone' })).toHaveCount(0)
  await bob.dialog.getByLabel('Name', { exact: true }).fill('Yard of Anna')
  await expect(bob.dialog.getByText('Others see “Garden”.')).toBeVisible()
  await bob.page.screenshot({ path: 'test-results/own-name.png' })
  await bob.dialog.getByRole('button', { name: 'Save' }).click()
  await expect(bob.page.getByRole('heading', { name: 'Yard of Anna' })).toBeVisible()
  await bob.saved((state) => state.projects.find(({ id }) => id === project.id)?.name).toBe('Yard of Anna')
  await app.open(`/project/${project.id}`, 'Garden')

  await edit(app)
  await dialog.getByLabel('Others can change the name, color and look').check()
  await page.screenshot({ path: 'test-results/members-edit.png' })
  await dialog.getByRole('button', { name: 'Save' }).click()
  await bob.saved((state) => state.projects.find(({ id }) => id === project.id)?.members_edit).toBe(true)
  await edit(bob)
  await bob.dialog.getByRole('radio', { name: 'For everyone' }).check()
  await expect(bob.dialog.getByLabel('Name', { exact: true })).toHaveValue('Garden')
  await bob.dialog.getByLabel('Name', { exact: true }).fill('Our garden')
  await bob.dialog.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('heading', { name: 'Our garden' })).toBeVisible()
  await expect(bob.page.getByRole('heading', { name: 'Our garden' })).toBeVisible()
  await bob.page.context().close()
})

test('names have some Markdown, and other tasks that are done or gone', async ({ app }) => {
  const { page } = app
  const link = (name: string, id: string) => `[${name}](${app.url}/today?task=${id})`
  await app.addTask('Buy paint')
  await app.addTask('Sand the wall')
  const paint = (await app.task('Buy paint'))!, sand = (await app.task('Sand the wall'))!
  await app.addTask(`**Ask** *Sam* about ${link('Paint', paint.id)} and \`this\``)
  await app.addTask(`After ${link('Sand', sand.id)}`)
  await app.addTask(`Like ${link('Old one', 'nothere')}`)
  await app.addTask('See [the shop](https://example.com/shop) for 2 * 3 * 4')
  await app.open('/inbox', 'Inbox')
  await page.getByRole('button', { name: 'Complete Sand the wall' }).click()
  const main = page.locator('main')
  await expect(main.getByRole('link', { name: 'Sand the wall' })).toHaveClass(/done/)
  await app.open('/inbox', 'Inbox')
  await expect(main.getByRole('link', { name: 'Sand the wall' })).toHaveClass(/done/)
  await expect(main.getByRole('button', { name: 'Complete Ask Sam about Paint and this' })).toBeVisible()
  await expect(main.getByText('Like Old one')).toBeVisible()
  await expect(main.getByRole('link', { name: 'Old one' })).toHaveCount(0)
  await expect(main.getByRole('link', { name: 'the shop' })).toHaveAttribute('href', 'https://example.com/shop')
  await page.waitForTimeout(700)
  await page.screenshot({ path: 'test-results/names.png' })
  await main.getByRole('link', { name: 'Buy paint' }).click()
  await expect(page).toHaveURL(new RegExp(paint.id))
})

test('waits for a task in another project, which not everyone can see', async ({ app, browser }) => {
  const { page, dialog } = app
  const shared = (await app.api<{ id: string }>('POST', '/projects', { name: 'Shared', color: 'teal', layout: 'list' })).id
  const own = (await app.api<{ id: string }>('POST', '/projects', { name: 'Own', color: 'red', layout: 'list' })).id
  await app.addTask('Buy near', { project_id: shared })
  const secret = await app.addTask('Buy secret', { project_id: own })
  await app.addTask('Paint', { project_id: shared })
  const ben = await joinProject(app, browser, shared)
  await app.open(`/project/${shared}`, 'Shared')
  await page.locator('main').getByText('Paint', { exact: true }).click({ button: 'right' })
  await page.getByRole('button', { name: 'Wait until…' }).click()
  await page.getByLabel('Type a date or find a task').fill('buy')
  const menu = page.locator('.panel:popover-open')
  await expect(menu.locator('.options button')).toHaveText([/Buy near/, /Buy secret\s*Own/])
  await page.screenshot({ path: 'test-results/wait-menu.png' })
  await menu.getByRole('button', { name: /Buy secret/ }).click()
  await app.savedTask('Paint').toMatchObject({ waits_for: secret.id })
  await expect(page.locator('main').getByText('Paint', { exact: true })).toHaveCount(0)

  // It's hidden for the other one too, without telling what it is.
  await ben.open('/waiting', 'Waiting')
  await ben.page.locator('main').getByText('Paint', { exact: true }).click()
  await expect(ben.dialog.getByText('Waiting for a task in another project')).toBeVisible()
  await expect(ben.page.getByText('Buy secret')).toHaveCount(0)
  await ben.page.screenshot({ path: 'test-results/wait-elsewhere.png' })
  await ben.page.keyboard.press('Escape')
  await app.api('POST', `/tasks/${secret.id}/complete`, { today: '2027-01-01' })
  // Without reloading.
  await expect(ben.page.locator('main').getByText('Paint', { exact: true })).toHaveCount(0)
  await ben.open(`/project/${shared}`, 'Shared')
  await expect(ben.page.locator('main').getByText('Paint', { exact: true })).toBeVisible()
  await expect(dialog).toHaveCount(0)
})

test('suggestions stay fast with many tasks', async ({ app }) => {
  test.setTimeout(120_000)
  const { page } = app
  const projects = Array.from({ length: 10 }, (_, p) => ({
    id: crypto.randomUUID(), inbox: false, name: `Project ${p}`, color: 'teal', layout: 'list', archived: false, sections: [],
    tasks: Array.from({ length: 2000 }, (_, i) => ({ task: { content: `Task ${i} of ${p}` }, comments: [] })),
  }))
  for (const project of projects) await app.api('POST', '/import', { projects: [project] })
  await app.open('/inbox', 'Inbox')
  await page.keyboard.press('q')
  const name = page.getByLabel('Task name').last()
  await name.fill('Paint wait until')
  await name.press('End')
  const list = page.getByRole('listbox', { name: 'Suggestions' })
  await name.press('Space')
  await expect(list.getByText('And 19900 more.')).toBeVisible()
  // How long the page is busy with each letter, compared to when there is nothing to suggest.
  const type = (text: string) => name.evaluate(async (field: HTMLTextAreaElement, text) => {
    const times: number[] = []
    for (const letter of text) {
      const start = performance.now()
      field.setRangeText(letter, field.value.length, field.value.length, 'end')
      field.dispatchEvent(new InputEvent('input', { bubbles: true }))
      await new Promise(requestAnimationFrame)
      await new Promise((resolve) => setTimeout(resolve))
      times.push(Math.round(performance.now() - start))
    }
    return times.sort((a, b) => a - b)[Math.floor(times.length / 2)]
  }, text)
  const busy = await type('task 1999 of 9')
  await expect(list.getByRole('option').first()).toHaveText(/Task 1999 of 9\s*Project 9/)
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  // Getting this many tasks takes some browsers a while.
  await expect.poll(async () => (await app.task('Paint'))?.waits_for, { timeout: 40_000 }).toEqual(expect.any(String))
  const plain = await type('something else')
  console.log(`ms for each letter: ${busy}, without suggestions: ${plain}`)
  // It's about 80 on a computer with nothing else to do, which isn't so while testing.
  expect(busy).toBeLessThan(plain + 2000)
})
