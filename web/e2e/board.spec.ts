import { App, expect, test } from './app'

const names = (state: Awaited<ReturnType<App['state']>>, section: string | null) =>
  state.tasks.filter((task) => task.section_id === section).toSorted((a, b) => a.position - b.position).map(({ content }) => content).join()

/** A project with sections, of which the first has a number of tasks. */
async function project(app: App, layout: 'list' | 'board', sections: string[], count: number) {
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout })
  const ids: string[] = []
  for (const name of sections) ids.push((await app.api('POST', `/projects/${id}/sections`, { name })).id)
  for (let i = 1; i <= count; i++) await app.addTask(`Task ${i}`, { project_id: id, section_id: ids[0] })
  await app.open(`/project/${id}`, 'Garden')
  if (count) await expect(app.row('Task 1').first()).toBeVisible()
  return { id: id as string, sections: ids }
}

test('columns scroll by themselves, with their name and button in reach', async ({ app }) => {
  const { page } = app
  await project(app, 'board', ['Long', 'Empty'], 30)
  const column = page.locator('.sections section').first()
  await expect(column.getByRole('button', { name: 'Add task' })).toBeInViewport()
  // More are shown on the way.
  await app.row('Task 5').hover()
  await expect(async () => {
    await page.mouse.wheel(0, 2000)
    await expect(app.row('Task 30')).toBeInViewport({ timeout: 200 })
  }).toPass({ timeout: 6000 })
  await expect(column.getByRole('heading', { name: 'Long' })).toBeInViewport()
  await expect(column.getByRole('button', { name: 'Add task' })).toBeInViewport()
  expect(await page.locator('main').evaluate((main) => main.scrollHeight - main.clientHeight)).toBeLessThan(2)
  // The field stays in view while adding several.
  await column.getByRole('button', { name: 'Add task' }).click()
  const field = column.getByLabel('Task name')
  for (const name of ['One more', 'And another']) {
    await field.fill(name)
    await field.press('Enter')
    await expect(app.row(name)).toBeVisible()
    await expect(field).toBeInViewport()
  }
})

test('shows a new task in a long column, without scrolling there first', async ({ app }) => {
  await project(app, 'board', ['Long'], 60)
  const column = app.page.locator('.sections section').first()
  await column.getByRole('button', { name: 'Add task' }).click()
  const field = column.getByLabel('Task name')
  await field.fill('Brand new')
  await field.press('Enter')
  await expect(app.row('Brand new')).toBeInViewport()
  await expect(field).toBeInViewport()
})

test('tasks can be dropped anywhere in a column, also when it is empty', async ({ app }) => {
  const { page } = app
  const { sections } = await project(app, 'board', ['Full', 'Empty'], 2)
  // Between the columns counts too.
  await app.drag(app.nameOf('Task 1'), page.locator('.sections section').nth(1), { x: -3, y: 420 })
  await app.saved((state) => names(state, sections[1])).toBe('Task 1')
  await expect(page.locator('html')).not.toHaveAttribute('data-dragging')
})

test('dragging to the side scrolls the board', async ({ app }) => {
  const { page } = app
  const { sections } = await project(app, 'board', ['A', 'B', 'C', 'D', 'E', 'F'], 1)
  const box = (await app.nameOf('Task 1').boundingBox())!
  await page.mouse.move(box.x + 20, box.y + 8)
  await page.mouse.down()
  await page.mouse.move(700, 300, { steps: 8 })
  await page.mouse.move(1190, 300, { steps: 8 })
  const groups = page.locator('.groups')
  await expect.poll(() => groups.evaluate((element) => element.scrollWidth - element.clientWidth - element.scrollLeft), { timeout: 15_000 }).toBeLessThan(2)
  const last = (await page.locator('.sections section').last().boundingBox())!
  await page.mouse.move(last.x + 100, 320, { steps: 8 })
  await page.waitForTimeout(500)
  await page.mouse.up()
  await app.saved((state) => names(state, sections[5])).toBe('Task 1')
})

test('drops a task on a project in the sidebar, which can be undone', async ({ app }) => {
  const { page } = app
  const other = await app.api('POST', '/projects', { name: 'Kitchen', color: 'red', layout: 'list' })
  const { id, sections } = await project(app, 'list', ['Beds'], 2)
  const link = page.locator('aside').getByRole('link', { name: 'Kitchen' })
  await app.drag(app.nameOf('Task 1'), link, { x: 60, y: 12 }, () => expect(link).toHaveAttribute('data-over'))
  await app.savedTask('Task 1').toMatchObject({ project_id: other.id, section_id: null })
  await expect(page.getByText('Task moved to Kitchen')).toBeVisible()
  await expect(app.row('Task 1')).toHaveCount(0)
  await app.undo()
  await app.savedTask('Task 1').toMatchObject({ project_id: id, section_id: sections[0] })
  await expect(app.row('Task 1')).toBeVisible()
  await expect(link).not.toHaveAttribute('data-over')
})

test('drops a task on a folded section', async ({ app }) => {
  const { page } = app
  const { sections } = await project(app, 'list', ['Beds', 'Lawn'], 1)
  await page.getByLabel('Show tasks in Lawn').click()
  await app.drag(app.nameOf('Task 1'), page.getByRole('heading', { name: 'Lawn' }), { x: 30, y: 10 })
  await app.savedTask('Task 1').toMatchObject({ section_id: sections[1] })
  await expect(page.getByLabel('Show tasks in Lawn')).toHaveAttribute('aria-expanded', 'false')
})

test('dragging a selected task brings the rest of the selection along', async ({ app }) => {
  const { page } = app
  const { sections } = await project(app, 'board', ['From', 'To'], 4)
  await app.row('Task 2').click({ modifiers: ['Control'] })
  await app.row('Task 4').click({ modifiers: ['Control'] })
  await app.drag(app.nameOf('Task 2'), page.locator('.sections section').nth(1), { x: 120, y: 200 }, () =>
    expect(page.locator('#dnd-action-dragged-el')).toHaveAttribute('data-count', '2'))
  await app.saved((state) => names(state, sections[1])).toBe('Task 2,Task 4')
  await app.saved((state) => names(state, sections[0])).toBe('Task 1,Task 3')
})

for (const layout of ['list', 'board'] as const)
  test(`adds a section next to another in a ${layout}`, async ({ app }) => {
    const { page } = app
    await project(app, layout, ['One', 'Three'], 1)
    await page.getByLabel('Section actions').nth(1).click()
    await page.getByRole('button', { name: layout === 'board' ? 'Add section to the left' : 'Add section above' }).click()
    await expect(page.getByLabel('Section name')).toBeFocused()
    await expect(page.locator('.section-form').getByRole('button', { name: 'Add' })).toBeInViewport({ ratio: 1 })
    await page.keyboard.type('Two')
    await page.keyboard.press('Enter')
    await expect(page.locator('.sections h2')).toHaveText(['One', 'Two', 'Three'])
    await expect(page.getByLabel('Section name')).toHaveCount(0)
    await app.saved((state) => state.sections.toSorted((a, b) => a.position - b.position).map(({ name }) => name).join()).toBe('One,Two,Three')
    // Changing your mind leaves nothing behind.
    await page.getByLabel('Section actions').first().click()
    await page.getByRole('button', { name: 'Add section', exact: false }).first().click()
    await expect(page.getByLabel('Section name')).toBeFocused()
    await page.getByRole('heading', { name: 'Garden' }).click()
    await expect(page.getByLabel('Section name')).toHaveCount(0)
    await expect(page.locator('.sections h2')).toHaveText(['One', 'Two', 'Three'])
  })

test('the sidebar scrolls along while dragging', async ({ app }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Last of all', color: 'red', layout: 'list' })
  const first = await app.api('POST', '/projects', { name: 'Start', color: 'teal', layout: 'list' })
  const others = await Promise.all(Array.from({ length: 30 }, (_, i) => app.api('POST', '/projects', { name: `Project ${i}`, color: 'blue', layout: 'list' })))
  await app.api('POST', '/projects/reorder', { ids: [first.id, ...others.map((other) => other.id), id] })
  await app.addTask('Far away', { project_id: first.id })
  await app.open(`/project/${first.id}`, 'Start')
  const box = (await app.nameOf('Far away').boundingBox())!
  await page.mouse.move(box.x + 20, box.y + 8)
  await page.mouse.down()
  await page.mouse.move(400, 500, { steps: 6 })
  await page.mouse.move(120, 785, { steps: 6 })
  const link = page.locator('aside').getByRole('link', { name: 'Last of all' })
  // Slower on a busy computer.
  await expect(link).toBeInViewport({ timeout: 20_000 })
  // Until it stops at the end.
  let top = -1
  await expect.poll(async () => { const before = top; top = (await link.boundingBox())!.y; return top - before }, { intervals: [200] }).toBe(0)
  const target = (await link.boundingBox())!
  await page.mouse.move(target.x + 50, target.y + 12, { steps: 6 })
  await page.mouse.up()
  await app.savedTask('Far away').toMatchObject({ project_id: id })
})

test('dragging works with a finger, to a column that is out of sight', async ({ browser, server, browserName }) => {
  test.skip(browserName !== 'chromium', 'only this one can imitate a finger')
  const context = await browser.newContext({ viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true })
  const page = await context.newPage()
  const app = new App(page, server.url)
  await app.signUp()
  const { sections } = await project(app, 'board', ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'], 1)
  const session = await context.newCDPSession(page)
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', x = 0, y = 0) => session.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] })
  const box = (await app.nameOf('Task 1').boundingBox())!
  const y = box.y + 8
  await touch('touchStart', box.x + 20, y)
  await page.waitForTimeout(450)
  for (let x = box.x + 20; x < 375; x += 25) {
    await touch('touchMove', x, y)
    await page.waitForTimeout(30)
  }
  const groups = page.locator('.groups')
  await expect.poll(() => groups.evaluate((element) => element.scrollLeft), { intervals: [30] }).toBeGreaterThan(280)
  // It stays there, instead of snapping back.
  await touch('touchMove', 200, y + 60)
  await page.waitForTimeout(600)
  expect(await groups.evaluate((element) => element.scrollLeft)).toBeGreaterThan(280)
  await touch('touchEnd')
  await expect.poll(async () => (await app.task('Task 1'))?.section_id).not.toBe(sections[0])
  expect(sections).toContain((await app.task('Task 1'))?.section_id)
  await context.close()
})

test('a section keeps its size while it is dragged', async ({ app }) => {
  const { page } = app
  const { sections } = await project(app, 'board', ['Long', 'Short', 'Empty'], 12)
  const title = page.getByRole('heading', { name: 'Long' })
  const box = (await title.boundingBox())!
  await page.mouse.move(box.x + 10, box.y + 8)
  await page.mouse.down()
  await page.mouse.move(box.x + 40, box.y + 20, { steps: 4 })
  const held = page.locator('#dnd-action-dragged-el')
  await expect(held).toBeVisible()
  // It looks the same outside of the board.
  await expect(held.locator('.section-title')).toHaveCSS('border-bottom-width', '0px')
  await page.evaluate(() => {
    const sizes = new Set<string>()
    Object.assign(window, { sizes })
    const look = () => {
      const element = document.querySelector<HTMLElement>('#dnd-action-dragged-el')
      if (element) sizes.add(`${Math.round(element.offsetWidth)} ${Math.round(element.offsetHeight)}`)
      requestAnimationFrame(look)
    }
    look()
  })
  for (const x of [400, 700, 300, 720]) {
    await page.mouse.move(box.x + x, box.y + 60, { steps: 12 })
    await page.waitForTimeout(250)
  }
  expect(await page.evaluate(() => [...(window as unknown as { sizes: Set<string> }).sizes])).toHaveLength(1)
  await page.mouse.up()
  await app.saved((state) => state.sections.toSorted((a, b) => a.position - b.position)[0].id).not.toBe(sections[0])
})

test('Escape closes the form for a new task, wherever the focus is', async ({ app }) => {
  const { page } = app
  await project(app, 'board', ['One'], 2)
  const column = page.locator('.sections section').first()
  const field = column.getByLabel('Task name')
  const ways = [
    () => field.click(),
    () => column.getByLabel('Description').click(),
    () => column.getByRole('button', { name: 'Close' }).focus(),
    () => column.locator('.pills').click({ position: { x: 200, y: 3 } }),
    () => page.getByRole('heading', { name: 'Garden' }).click(),
  ]
  for (const focus of ways) {
    await column.getByRole('button', { name: 'Add task' }).click()
    await expect(field).toBeFocused()
    await focus()
    await page.keyboard.press('Escape')
    await expect(field).toHaveCount(0)
  }
  // Something on top of it closes first.
  await column.getByRole('button', { name: 'Add task' }).click()
  await column.getByRole('button', { name: 'Priority' }).click()
  await page.keyboard.press('Escape')
  await expect(field).toBeVisible()
})

test('the form above another task has one border', async ({ app }) => {
  const { page } = app
  await project(app, 'board', ['One'], 2)
  await app.row('Task 2').click({ button: 'right' })
  await page.getByRole('button', { name: 'Add task above' }).click()
  const form = page.locator('.sections form')
  await expect(form).toBeVisible()
  expect(await form.evaluate((element) => [element, element.parentElement!].map((each) => getComputedStyle(each).borderTopWidth))).toEqual(['1px', '0px'])
})
