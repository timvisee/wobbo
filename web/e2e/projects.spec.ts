import type { Locator } from '@playwright/test'
import { expect, test, type App } from './app'

async function board(app: App, layout: 'list' | 'board') {
  const project = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout })
  const sections: string[] = []
  for (const name of ['One', 'Two', 'Three']) sections.push((await app.api('POST', `/projects/${project.id}/sections`, { name })).id)
  await app.addTask('First', { project_id: project.id, section_id: sections[0] })
  await app.addTask('Second', { project_id: project.id, section_id: sections[1] })
  await app.open('/project/' + project.id, 'Home')
  await expect(app.row('Second')).toBeVisible()
  return { project: project.id as string, sections }
}
const order = (state: Awaited<ReturnType<App['state']>>) => state.sections.toSorted((a, b) => a.position - b.position).map((section) => section.name).join()
const placeholder = (app: App) => async () => {
  await expect(app.page.locator('[data-is-dnd-shadow-item-internal]')).toHaveCount(1)
  expect(await app.page.locator('[data-is-dnd-shadow-item-internal]').evaluate((element) => { const style = getComputedStyle(element, '::before'); return [style.visibility, style.outlineStyle] })).toEqual(['visible', 'dashed'])
}

test('creates a project with sections', async ({ app }) => {
  const { page } = app
  await page.getByRole('button', { name: 'New project' }).click()
  await app.dialog.getByLabel('Name').fill('House move')
  await app.dialog.getByLabel('teal').check()
  await page.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'House move' })).toBeVisible()
  await page.getByLabel('Project actions').click()
  await page.getByRole('button', { name: 'Add section' }).click()
  await page.getByPlaceholder('Section name').fill('To do')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { name: 'To do' })).toBeVisible()
  await app.saved(order).toBe('To do')
  // Folding is remembered.
  await page.getByLabel('Show tasks in To do').click()
  await page.reload()
  await expect(page.getByLabel('Show tasks in To do')).toHaveAttribute('aria-expanded', 'false')
})

for (const layout of ['list', 'board'] as const) {
  test(`drags tasks between sections of a ${layout}`, async ({ app }) => {
    const { sections } = await board(app, layout)
    await app.drag(app.nameOf('Second'), app.nameOf('First'), { x: 30, y: 8 }, placeholder(app))
    await app.savedTask('Second').toMatchObject({ section_id: sections[0] })
    await app.page.reload()
    await expect(app.page.locator('.sections section').first().getByText('Second')).toBeVisible()
  })

  test(`drags sections of a ${layout}`, async ({ app }) => {
    await board(app, layout)
    const name = (text: string) => app.page.getByRole('heading', { name: text, exact: true })
    await app.drag(name('Two'), name('One'), layout === 'list' ? { x: 30, y: 12 } : { x: 60, y: 12 }, placeholder(app))
    await app.saved(order).toBe('Two,One,Three')
    await expect(app.page.locator('.sections h2')).toHaveText(['Two', 'One', 'Three'])
    await expect(app.page.locator('.sections section').first().getByText('Second')).toBeVisible()
  })
}

test('a dragged section or task keeps the color of the project', async ({ app }) => {
  const { project } = await board(app, 'board')
  await app.api('PUT', `/projects/${project}/look`, { look: { tint: 'brown' } })
  await app.page.reload()
  await expect(app.page.locator('main')).toHaveAttribute('data-tint', 'brown')
  const colors = (card: Locator) => card.evaluate((element) => { const { backgroundColor, borderTopColor } = getComputedStyle(element); return [backgroundColor, borderTopColor] })
  const before = await colors(app.row('First'))
  const dragged = app.page.locator('#dnd-action-dragged-el')
  const name = (text: string) => app.page.getByRole('heading', { name: text, exact: true })
  await app.drag(name('Two'), name('One'), { x: 60, y: 12 }, async () => expect(await colors(dragged.locator('.task').first())).toEqual(before))
  await app.drag(app.nameOf('Second'), app.nameOf('First'), { x: 30, y: 8 }, async () => expect(dragged).toHaveAttribute('data-tint', 'brown'))
})

test('sections move from their menu too', async ({ app }) => {
  await board(app, 'board')
  await app.page.getByLabel('Section actions').first().click()
  await app.page.getByRole('button', { name: 'Move right' }).click()
  await app.saved(order).toBe('Two,One,Three')
})

test('a board works on a phone, also with a long name and without dragging', async ({ app }) => {
  const { page } = app
  await page.setViewportSize({ width: 390, height: 844 })
  const { project, sections } = await board(app, 'board')
  await app.api('PATCH', '/projects/' + project, { name: 'Renovating the bathroom and the bedroom next to it' })
  await page.reload()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(/Renovating/)
  const title = (await page.getByRole('heading', { level: 1 }).boundingBox())!
  const share = (await page.getByRole('button', { name: 'Share', exact: true }).boundingBox())!
  expect(title.width).toBeGreaterThan(300)
  expect(share.y).toBeGreaterThanOrEqual(title.y + title.height)
  // Columns move to the very edge of the screen.
  const groups = (await page.locator('.groups').boundingBox())!
  expect([groups.x, groups.width]).toEqual([0, 390])
  // The sections of this project come first.
  await app.nameOf('First').click()
  await app.dialog.getByRole('button', { name: /Home|Renovating/ }).last().click()
  const options = page.locator('[popover] .options button')
  await expect(options).toHaveText([/Renovating/, /One/, /Two/, /Three/, /Inbox/])
  await options.nth(2).click()
  await app.savedTask('First').toMatchObject({ section_id: sections[1] })
})

test('an empty board says what to do right below it', async ({ app }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Home', color: 'teal', layout: 'board' })
  await app.open('/project/' + id, 'Home')
  const column = (await app.page.locator('.groups').boundingBox())!
  const hint = (await app.page.getByRole('heading', { name: 'A fresh start' }).boundingBox())!
  expect(hint.y - column.y - column.height).toBeLessThan(200)
})

test('adding a task fits in a narrow section, and suggestions do not get cut off', async ({ app }) => {
  const { page } = app
  const { project } = await board(app, 'board')
  await app.api('PATCH', '/projects/' + project, { name: 'A project with quite a long name for a pill' })
  await app.addTask('Labels', { labels: Array.from({ length: 14 }, (_, i) => `tag${String(i).padStart(2, '0')}`) })
  await page.reload()
  const column = page.locator('.sections section').nth(1)
  await column.getByRole('button', { name: 'Add task' }).click()
  await column.getByLabel('Task name').fill('Water plants every Sunday @averyveryverylonglabelthatkeepsgoingon p2')
  const outer = (await column.boundingBox())!
  for (const button of await column.locator('.editor button').all()) {
    const box = (await button.boundingBox())!
    expect(box.x).toBeGreaterThanOrEqual(outer.x)
    expect(box.x + box.width).toBeLessThanOrEqual(outer.x + outer.width)
  }
  await column.getByRole('button', { name: 'Close' }).click()

  await page.keyboard.press('q')
  await app.dialog.getByLabel('Task name').fill('Water plants @')
  const list = page.getByRole('listbox')
  await expect(list.getByRole('option')).toHaveCount(14)
  const [box, dialog] = [(await list.boundingBox())!, (await app.dialog.boundingBox())!]
  expect(box.y + box.height).toBeGreaterThan(dialog.y + dialog.height)
  expect(box.y + box.height).toBeLessThanOrEqual(800)
  for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Water plants @tag12 ')
})

test('the sidebar hides and shows', async ({ app }) => {
  const link = app.page.getByRole('link', { name: 'Upcoming' })
  await app.page.keyboard.press('m')
  await expect(link).toBeHidden()
  await app.page.getByLabel('Show sidebar').click()
  await expect(link).toBeVisible()
})

for (const layout of ['list', 'board'] as const)
  test(`adds tasks above another in a ${layout}`, async ({ app }) => {
    const { page } = app
    const { project, sections } = await board(app, layout)
    await app.addTask('Last', { project_id: project, section_id: sections[0] })
    const inOrder = (state: Awaited<ReturnType<App['state']>>) => state.tasks.filter((task) => task.section_id === sections[0]).toSorted((a, b) => a.position - b.position).map(({ content }) => content).join()
    await app.row('Last').click({ button: 'right' })
    await page.getByRole('button', { name: 'Add task above' }).click()
    await expect(page.getByLabel('Task name')).toBeFocused()
    await page.keyboard.type('Two')
    await page.keyboard.press('Enter')
    await page.keyboard.type('Three')
    // To the description and back.
    await page.keyboard.press('ArrowDown')
    await expect(page.getByLabel('Description')).toBeFocused()
    await page.keyboard.press('ArrowUp')
    await expect(page.getByLabel('Task name')).toBeFocused()
    await page.keyboard.press('Enter')
    await app.saved(inOrder).toBe('First,Two,Three,Last')
    await expect(page.locator('.sections section').first().locator('[data-task]')).toHaveText([/First/, /Two/, /Three/, /Last/])
    await page.keyboard.press('Escape')
    await expect(page.getByLabel('Task name')).toHaveCount(0)
    // Not when something else decides on the order.
    await app.open('/today', 'Today')
    await app.addTask('Now', { due_date: new Date().toLocaleDateString('sv') })
    await app.row('Now').click({ button: 'right' })
    await expect(page.getByRole('button', { name: 'Duplicate' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Add task above' })).toHaveCount(0)
  })
