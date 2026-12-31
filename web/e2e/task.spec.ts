import { day, expect, newPerson, test } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

test('goes to tasks that arrive after opening one', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('One')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('One')).toBeVisible()
  await page.waitForTimeout(1500) // Until it's stored on this device.
  // This device doesn't know about the second one yet.
  await page.goto('about:blank')
  await page.request.post(`${app.url}/api/tasks`, { headers: { origin: app.url }, data: { content: 'Two' } })
  let answer = () => {}
  const waits = new Promise<void>((done) => (answer = done))
  await page.route('**/api/state', async (route) => { await waits; await route.continue() })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('One').click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('One')
  answer()
  await dialog.getByLabel('Next task').click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('Two')
})

test('goes to the next and previous task from an open one', async ({ app }) => {
  const { page, dialog } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  await app.open('/inbox', 'Inbox')
  const name = dialog.getByLabel('Task name')
  await app.nameOf('One').click()
  await expect(dialog.getByLabel('Previous task')).toBeDisabled()
  await dialog.getByLabel('Next task').click()
  await expect(name).toHaveValue('Two')
  // What is typed gets saved on the way, and letters in a field are just that.
  await dialog.getByLabel('Description', { exact: true }).fill('jam')
  await dialog.getByLabel('Description', { exact: true }).press('j')
  await expect(name).toHaveValue('Two')
  await dialog.getByLabel('Next task').click()
  await app.saved((state) => state.tasks.find(({ content }) => content === 'Two')?.description).toBe('jamj')
  await expect(name).toHaveValue('Three')
  await expect(dialog.getByLabel('Next task')).toBeDisabled()
  await page.keyboard.press('k')
  await expect(name).toHaveValue('Two')
  await page.keyboard.press('1')
  await app.saved((state) => state.tasks.find(({ content }) => content === 'Two')?.priority).toBe(1)
  await page.keyboard.press('d')
  await expect(page.getByLabel('Type a date')).toBeFocused()
  await page.keyboard.press('Escape')
  // Closing continues in the list where you ended up, in one step.
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(app.nameOf('Two')).toBeFocused()
  await app.nameOf('Two').press('Enter')
  await page.keyboard.press('e')
  await expect(dialog).toHaveCount(0)
  await app.saved((state) => state.tasks.map(({ content }) => content)).toEqual(['One', 'Three'])
})

test('keeps going through the same tasks when one moves away', async ({ app }) => {
  const { page, dialog } = app
  const today = await day(app, 0)
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content, { due_date: today })
  await app.open('/today', 'Today')
  await app.nameOf('Two').click()
  await dialog.getByRole('button', { name: /^Date/ }).click()
  await page.getByRole('button', { name: /^Tomorrow/ }).click()
  await expect(app.row('Two')).toHaveCount(0)
  await dialog.getByLabel('Next task').click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('Three')
  await dialog.getByLabel('Previous task').click()
  await expect(dialog.getByLabel('Task name')).toHaveValue('Two')
})

test('shows lists in descriptions, and boxes to check off', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('Camping')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Camping').click()
  const description = dialog.getByLabel('Description', { exact: true })
  await description.click()
  // Enter continues the list, and ends it on an empty line.
  await page.keyboard.type('Bring:\n- [ ] Tent\nStove\n\nThanks')
  await expect(description).toHaveValue('Bring:\n- [ ] Tent\n- [ ] Stove\nThanks')
  await description.press('ControlOrMeta+Enter')
  await dialog.getByRole('checkbox', { name: 'Stove' }).click()
  await app.saved((state) => state.tasks[0].description).toBe('Bring:\n- [ ] Tent\n- [x] Stove\nThanks')
  await expect(dialog.getByRole('checkbox', { name: 'Stove' })).toBeChecked()
  // A click anywhere else edits it.
  await dialog.getByText('Bring:').click()
  await expect(description).toBeFocused()
})

test('picks an existing label with Enter, and clears the time', async ({ app }) => {
  const { page, dialog } = app
  await app.addTask('Other', { labels: ['shopping'] })
  await app.addTask('Milk', { due_date: await day(app, 1), due_time: '09:00' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Milk').click()
  await dialog.getByRole('button', { name: /^Labels/ }).click()
  const find = page.getByLabel('Find or create a label')
  for (const text of ['Sho', 'home']) {
    await find.fill(text)
    await find.press('Enter')
  }
  await app.saved((state) => state.tasks.find(({ content }) => content === 'Milk')?.labels.toSorted()).toEqual(['home', 'shopping'])
  await page.keyboard.press('Escape')
  await dialog.getByRole('button', { name: /^Date/ }).click()
  await page.getByRole('button', { name: 'Clear', exact: true }).click()
  await app.saved((state) => state.tasks.find(({ content }) => content === 'Milk')).toMatchObject({ due_time: null, due_date: await day(app, 1) })
})

test('keeps what was typed when a form for a new task closes', async ({ app }) => {
  const { page, dialog } = app
  await page.keyboard.press('q')
  await dialog.getByLabel('Task name').fill('Half')
  await dialog.getByLabel('Description', { exact: true }).fill('With details')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByLabel('Description', { exact: true })).toHaveValue('With details')
  await dialog.getByLabel('Task name').press('Enter')
  await page.keyboard.press('Escape')
  await app.open('/inbox', 'Inbox')
  const add = page.locator('main').getByRole('button', { name: 'Add task' })
  await add.click()
  await page.getByLabel('Task name').fill('Inline')
  await page.keyboard.press('Escape')
  await add.click()
  await expect(page.getByLabel('Task name')).toHaveValue('Inline')
  await page.keyboard.press('Enter')
  await expect(page.getByLabel('Task name')).toHaveValue('')
  await page.keyboard.press('Escape')
  await add.click()
  await expect(page.getByLabel('Task name')).toHaveValue('')
})

test('Enter starts a new line in a comment on a phone', async ({ browser, server, browserName }) => {
  test.skip(browserName === 'firefox', 'does not imitate phones')
  const app = await newPerson(browser, server.url, { viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true })
  await app.signUp()
  await app.addTask('Talk')
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Talk').tap()
  const comment = app.dialog.getByLabel('Comment', { exact: true })
  await comment.fill('One')
  await comment.press('Enter')
  await comment.pressSequentially('Two')
  await expect(comment).toHaveValue('One\nTwo')
  await app.dialog.getByRole('button', { name: 'Send' }).tap()
  await app.saved((state) => state.tasks[0].comment_count).toBe(1)
  await app.page.context().close()
})

test('changes a comment', async ({ app }) => {
  const { page, dialog } = app
  const { id } = await app.addTask('Talk')
  await app.api('POST', `/tasks/${id}/comments`, { content: 'Tpyo' })
  await app.open('/inbox', 'Inbox')
  await app.nameOf('Talk').click()
  const contents = () => app.api<{ content: string }[]>('GET', `/tasks/${id}/comments`).then((all) => all.map(({ content }) => content))
  await dialog.getByRole('button', { name: 'Edit comment' }).click()
  const field = dialog.getByRole('textbox', { name: 'Edit comment' })
  await expect(field).toBeFocused()
  await field.fill('Never mind')
  await page.keyboard.press('Escape')
  await expect(dialog.getByText('Tpyo')).toBeVisible()
  await dialog.getByRole('button', { name: 'Edit comment' }).click()
  await field.fill('Typo')
  await page.keyboard.press('Enter')
  await expect(dialog.getByText('Typo')).toBeVisible()
  await expect.poll(contents).toEqual(['Typo'])
  // Changes by others show up while it is open.
  const [{ id: comment }] = await app.api<{ id: string }[]>('GET', `/tasks/${id}/comments`)
  await app.api('PATCH', `/comments/${comment}`, { content: 'From my phone' })
  await expect(dialog.getByText('From my phone')).toBeVisible()
})

test('the form stays in view while adding one task after another', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 1000, height: 420 })
  await app.open('/inbox', 'Inbox')
  await page.locator('main').getByRole('button', { name: 'Add task' }).click()
  for (let i = 1; i <= 8; i++) {
    await page.getByLabel('Task name').fill(`Task ${i}`)
    await page.keyboard.press('Enter')
    await expect(app.nameOf(`Task ${i}`)).toBeVisible()
  }
  await expect(page.locator('main form').getByRole('button', { name: 'Add', exact: true })).toBeInViewport({ ratio: 1 })
})

test('says once that tasks were added, in a sentence that reads well', async ({ app }) => {
  const { page } = app
  await page.keyboard.press('q')
  for (const text of ['One', 'Two', 'Three']) {
    await app.dialog.getByLabel('Task name').fill(text)
    await page.keyboard.press('Enter')
  }
  await expect(page.locator('.toast')).toHaveCount(1)
  // The button is about the last one.
  await page.locator('.toast').getByRole('button', { name: 'Open' }).click()
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Three')
  await page.keyboard.press('Escape')
  await app.quickAdd('Later wait until tomorrow')
  await expect(page.getByText(/hidden until tomorrow$/)).toBeVisible()
})
