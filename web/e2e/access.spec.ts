// Using the app with a screen reader, only a keyboard, large text or high contrast.
import { expect, test, type App } from './app'

const PAGES = [
  '/today', '/upcoming', '/inbox', '/plan', '/waiting', '/completed', '/statistics', '/trash', '/activity', '/label/home', '/settings', '/settings/account', '/settings/labels',
  '/settings/templates', '/settings/data', '/settings/api', '/settings/about', '/admin', '/admin/people', '/admin/maintenance', '/admin/log', '/nowhere',
]
/** What is only read out. */
const spoken = (app: App) => app.page.locator('.visually-hidden[aria-live=polite]').first()

async function fill(app: App) {
  const today = await app.page.evaluate(() => new Date().toLocaleDateString('sv'))
  for (const [i, content] of ['One', 'Two', 'Three'].entries()) await app.addTask(content, { due_date: today, priority: i + 1, labels: ['home'] })
}
async function visit(app: App, path: string) {
  await app.page.goto(app.url + path)
  await expect(app.page.locator('main h1')).toBeVisible()
  await expect(app.page.getByRole('progressbar', { name: 'Loading' })).toHaveCount(0)
}

test('every page has a title, a heading and names for its controls', async ({ app }) => {
  test.slow()
  await fill(app)
  const titles = new Set<string>()
  for (const path of PAGES) {
    await visit(app, path)
    await expect(app.page.locator('main h1'), path).toHaveCount(1)
    titles.add(await app.page.title())
    const outline = await app.page.locator('body').ariaSnapshot()
    expect(outline.split('\n').filter((line) => /^\s*- '?(button|link|textbox|combobox|checkbox|radio|slider|spinbutton)(?!group| ")/.test(line)), path).toEqual([])
  }
  expect(titles.size).toBe(PAGES.length)
  expect([...titles]).toContain('Not found · Wobbo')
})

test('opening a page is read out, and the keyboard can go straight to it', async ({ app }) => {
  const { page } = app
  await fill(app)
  await visit(app, '/today')
  await page.keyboard.press('Tab')
  const skip = page.getByRole('link', { name: 'Skip to content' })
  await expect(skip).toBeFocused()
  await expect(skip).toBeInViewport()
  await page.keyboard.press('Enter')
  await expect(page.locator('main')).toBeFocused()

  await app.nameOf('One').focus()
  await page.keyboard.press('g')
  await page.keyboard.press('i')
  await expect(spoken(app)).toHaveText('Inbox')
  // The task is gone, along with the focus.
  await expect(page.locator('main')).toBeFocused()
})

test('menus work with the keyboard and say what is chosen', async ({ app }) => {
  const { page } = app
  await fill(app)
  await visit(app, '/today')
  await app.nameOf('Two').click()
  const button = app.dialog.getByRole('button', { name: /^Priority/ })
  await button.focus()
  await page.keyboard.press('Enter')
  const option = (name: string) => app.dialog.locator('[popover]').getByRole('button', { name, exact: true })
  await expect(option('Urgent').or(option('High')).first()).toBeFocused()
  await expect(app.dialog.locator('[popover] [aria-pressed=true]')).toHaveCount(1)
  const options = app.dialog.locator('[popover] .menu button')
  await page.keyboard.press('End')
  await expect(options.last()).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(options.first()).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await expect(options.last()).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(options).toHaveCount(0)
  await expect(app.dialog).toHaveCount(1)
  await button.focus()
  await page.keyboard.press('Enter')
  await expect(options.first()).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(button).toBeFocused()
  await page.keyboard.press('Escape')

  // The next menu takes the place of the first.
  await page.locator('main [data-task]').first().getByRole('button', { name: 'More actions' }).focus()
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'Move to…' }).press('Enter')
  await expect(page.getByLabel('Find a project')).toBeFocused()
})

test('tasks are moved, selected and undone with the keyboard', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  await visit(app, '/inbox')
  await expect(page.locator('main [data-task]')).toHaveCount(3)
  await app.nameOf('One').focus()
  await page.keyboard.press('Alt+ArrowDown')
  await expect(spoken(app)).toHaveText('Moved to 2 of 3')
  await expect(app.nameOf('One')).toBeFocused()
  await expect(page.locator('main [data-open]')).toContainText(['Two', 'One', 'Three'])
  await page.keyboard.press('Alt+ArrowDown')
  await expect(spoken(app)).toHaveText('Moved to 3 of 3')
  await page.keyboard.press('Alt+ArrowDown')
  await expect(spoken(app)).toHaveText('Already at the bottom')

  await page.keyboard.press('s')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('s')
  await expect(page.getByRole('toolbar').getByText('2 selected')).toBeVisible()
  await expect(app.nameOf('Two')).toHaveAccessibleName(/^Selected:/)
  await page.keyboard.press('e')
  await expect(app.row('Two')).toHaveCount(0)
  await page.keyboard.press('z')
  await expect(app.row('Two')).toHaveCount(1)
  await expect(app.row('One')).toHaveCount(1)

  await app.nameOf('Three').focus()
  await page.keyboard.press('d')
  await expect(page.getByRole('group', { name: 'Date', exact: true }).getByLabel('Type a date')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(app.nameOf('Three')).toBeFocused()
})

test('subtasks can be moved in the details of a task', async ({ app }) => {
  const { page } = app
  const { id } = await app.addTask('Trip')
  for (const content of ['Pack', 'Drive']) await app.addTask(content, { parent_id: id })
  await visit(app, `/inbox?task=${id}`)
  const names = app.dialog.locator('[data-task] [data-open]')
  await names.first().focus()
  await page.keyboard.press('Alt+ArrowDown')
  await expect(names).toContainText(['Drive', 'Pack'])
  await expect(names.last()).toBeFocused()
  await expect(app.dialog.locator('.visually-hidden[aria-live=polite]').last()).toHaveText('Moved to 2 of 2')
})

test('text and controls can be read with every color', async ({ app }) => {
  await visit(app, '/settings')
  const hard = await app.page.evaluate(() => {
    const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!
    const probe = document.body.appendChild(document.createElement('i'))
    const luminance = (color: string) => {
      probe.style.color = color
      context.fillStyle = getComputedStyle(probe).color
      context.fillRect(0, 0, 1, 1)
      const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((value) => (value / 255 <= 0.04045 ? value / 255 / 12.92 : ((value / 255 + 0.055) / 1.055) ** 2.4))
      return 0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    const contrast = (a: string, b: string) => {
      const [low, high] = [luminance(`var(--${a})`), luminance(`var(--${b})`)].sort((a, b) => a - b)
      return (high + 0.05) / (low + 0.05)
    }
    const hard: string[] = []
    const check = (front: string, back: string, least: number) => {
      const { theme, accent } = document.documentElement.dataset
      const found = contrast(front, back)
      if (found < least) hard.push(`${theme} ${accent}: ${front} on ${back} is ${found.toFixed(2)}`)
    }
    const surfaces = ['bg', 'bg-side', 'bg-raised', 'bg-row', 'bg-column', 'bg-hover']
    for (const theme of ['light', 'dark']) for (const accent of ['green', 'apricot', 'blue', 'violet', 'rose', 'amber', 'slate']) {
      Object.assign(document.documentElement.dataset, { theme, accent })
      for (const back of surfaces) for (const front of ['text', 'muted', 'accent', 'danger', 'today', 'soon']) check(front, back, 4.4)
      for (const back of surfaces.slice(0, 5)) for (const front of ['p1', 'p2', 'p3', 'p4']) check(front, back, 3)
      for (const front of ['text', 'muted', 'accent']) check(front, 'accent-soft', 4.4)
      check('on-accent', 'fill', 4.5)
    }
    return hard
  })
  expect(hard).toEqual([])
})

test('fits when zoomed in', async ({ app }) => {
  test.slow()
  await fill(app)
  // A window of 1280 wide at 200% and 400%.
  for (const size of [{ width: 640, height: 400 }, { width: 320, height: 400 }]) {
    await app.page.setViewportSize(size)
    for (const path of PAGES) {
      await visit(app, path)
      expect(await app.page.evaluate(() => {
        const main = document.querySelector('main')!
        return Math.max(main.scrollWidth - main.clientWidth, document.documentElement.scrollWidth - innerWidth)
      }), `${path} at ${size.width}`).toBeLessThanOrEqual(1)
    }
  }
})

test('only what is done looks checked with high contrast', async ({ app, browserName }) => {
  test.skip(browserName === 'webkit', 'has no such mode')
  await fill(app)
  await app.page.emulateMedia({ forcedColors: 'active' })
  await visit(app, '/today')
  await app.page.mouse.move(0, 0)
  await expect(app.row('One').locator('.check svg')).toBeHidden()
  await app.nameOf('One').focus()
  await app.page.keyboard.press('s')
  await expect(app.row('One')).toHaveCSS('outline-style', 'solid')
  await app.nameOf('Two').focus()
  await expect(app.row('One')).toHaveCSS('outline-style', 'dashed')
})

test('the keyboard has somewhere to go on after what it was on is gone', async ({ app }) => {
  const { page } = app
  for (const content of ['One', 'Two', 'Three']) await app.addTask(content)
  const { id } = await app.api<{ id: string }>('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  await visit(app, '/inbox')

  // The bar with actions goes away along with the selection.
  await app.nameOf('One').focus()
  await page.keyboard.press('s')
  await expect(spoken(app)).toHaveText('1 selected')
  await page.getByRole('toolbar').getByRole('button', { name: 'Move to' }).press('Enter')
  await page.keyboard.type('Garden')
  await page.keyboard.press('Enter')
  await expect(page.getByText('Task moved to Garden')).toBeVisible()
  await expect(app.nameOf('Two')).toBeFocused()

  await visit(app, `/project/${id}`)
  for (const name of ['Front', 'Back']) await app.api('POST', `/projects/${id}/sections`, { name })
  await expect(page.getByRole('heading', { name: 'Back' })).toBeVisible()
  const actions = page.getByRole('button', { name: 'Section actions' })
  await actions.first().press('Enter')
  await page.getByRole('button', { name: 'Move down' }).press('Enter')
  await expect(spoken(app)).toHaveText('Moved to 2 of 2')
  await expect(actions.last()).toBeFocused()
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'Rename' }).press('Enter')
  await expect(page.getByLabel('Section name')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(actions.last()).toBeFocused()
})

test('signing in opens a page, which is read out', async ({ app }) => {
  const { page } = app
  await app.api('POST', '/auth/logout')
  await page.reload()
  await app.signIn()
  await expect(spoken(app)).toHaveText('Today')
  await expect(page.locator('main')).toBeFocused()
  // Also after something opened from there.
  await page.keyboard.press('q')
  await expect(app.dialog.getByLabel('Task name')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('main')).toBeFocused()
})

test('guests can check off one thing after another with the keyboard', async ({ app }) => {
  const { page } = app
  const { id } = await app.api<{ id: string }>('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  for (const content of ['Rake', 'Mow']) await app.addTask(content, { project_id: id })
  await app.api('POST', `/projects/${id}/links`, { name: 'Friends', view: true, complete: true })
  const [{ token }] = await app.api<{ token: string }[]>('GET', `/projects/${id}/links`)
  await page.goto(`${app.url}/shared/${token}`)
  await page.getByRole('button', { name: 'Check off Rake' }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: 'Uncheck Rake' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Check off Mow' })).toBeFocused()
})

test('shortcuts of a single letter can be turned off', async ({ app }) => {
  const { page } = app
  await fill(app)
  await visit(app, '/today')
  await page.keyboard.press('Control+k')
  await page.keyboard.type('voice')
  await page.getByRole('option', { name: /Turn shortcuts on or off/ }).click()
  await expect(page.getByRole('heading', { name: 'Keyboard' })).toBeFocused()
  await page.getByRole('checkbox', { name: /Shortcuts of a single letter/ }).uncheck()

  await visit(app, '/today')
  await expect(page.locator('aside kbd')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Hide sidebar' })).toHaveAttribute('title', 'Hide sidebar')
  await app.nameOf('One').focus()
  for (const key of ['q', '/', '?', 'm', 'j', 'e', 'x', 'd', 's', '3', 'g', 'i']) await page.keyboard.press(key)
  await expect(app.nameOf('One')).toBeFocused()
  await expect(app.dialog).toHaveCount(0)
  await expect(page).toHaveURL(/\/today$/)
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('One')
  for (const key of ['j', '4', 'e']) await page.keyboard.press(key)
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('One')
  await page.keyboard.press('Escape')
  await app.savedTask('One').toMatchObject({ priority: 1, completed_at: null })

  // These don't type anything, so they keep working.
  await page.keyboard.press('ArrowDown')
  await expect(app.nameOf('Two')).toBeFocused()
  await page.keyboard.press('Delete')
  await expect(app.row('Two')).toHaveCount(0)
  await page.keyboard.press('Control+z')
  await expect(spoken(app)).toHaveText('Undone')
  await expect(app.row('Two')).toHaveCount(1)
  await page.getByRole('button', { name: /Anna/ }).first().click()
  await page.getByRole('button', { name: 'Tips and shortcuts' }).click()
  await expect(app.dialog.getByText('turned off on this device')).toBeVisible()
  await expect(app.dialog.getByText('Add a task', { exact: true })).toHaveCount(0)
})

test('a recognized word becomes plain text with the keyboard', async ({ app }) => {
  await visit(app, '/inbox')
  await app.page.keyboard.press('q')
  const name = app.dialog.getByLabel('Task name')
  await name.pressSequentially('Read Friday')
  await expect(app.dialog.locator('mark')).toHaveText('Friday')
  await name.press('Control+Space')
  await expect(app.dialog.locator('mark')).toHaveCount(0)
  await name.press('Control+Space')
  await expect(app.dialog.locator('mark')).toHaveText('Friday')
  await name.press('Control+Space')
  await name.press('Enter')
  await app.savedTask('Read Friday').toMatchObject({ due_date: null })
})

test('completing with the keyboard goes on at the next task', async ({ app }) => {
  await fill(app)
  await visit(app, '/today')
  await app.row('One').getByLabel('Complete One').focus()
  await app.page.keyboard.press('Space')
  await expect(app.row('One')).toHaveCount(0)
  await expect(app.nameOf('Two')).toBeFocused()
})
