import { day, expect, test } from './app'
import type { App } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

const css = (app: App, selector: string, property: string) => app.page.locator(selector).first().evaluate((element, property) => getComputedStyle(element).getPropertyValue(property), property)
/** What dragging in the color picker of the browser does, and closing it. */
async function choose(app: App, name: string, color: string, done = true) {
  await app.page.getByLabel(`${name} color`, { exact: true }).evaluate((input: HTMLInputElement, [color, done]) => {
    input.value = color as string
    input.dispatchEvent(new Event('input', { bubbles: true }))
    if (done) input.dispatchEvent(new Event('change', { bubbles: true }))
  }, [color, done] as const)
}
const openAdvanced = async (app: App) => {
  await app.open('/settings', 'Settings')
  await app.page.getByRole('button', { name: 'Customize…' }).click()
}
const saved = (app: App) => app.saved((state) => state.user.settings.look)

test('colors are previewed, saved, undone and applied before the app loads', async ({ app }) => {
  const { page } = app
  await app.addTask('Water plants', { due_date: await day(app, 0) })
  await app.open('/settings', 'Settings')
  await expect(page.getByLabel('Background color')).toHaveCount(0)
  await page.getByRole('button', { name: 'Customize…' }).click()

  await choose(app, 'Background', '#f3e7cf', false)
  expect(await css(app, 'html', 'background-color')).toBe('rgb(243, 231, 207)')
  expect((await app.state()).user.settings.look).toBeUndefined()
  await choose(app, 'Background', '#f3e7cf')
  await choose(app, 'Sidebar', '#16203a')
  await choose(app, 'Tasks', '#203a16')
  await saved(app).toEqual({ light: { background: '#f3e7cf', sidebar: '#16203a', tasks: '#203a16' } })
  expect(await css(app, 'aside', 'color-scheme')).toBe('dark')
  expect(await css(app, '.preview .task', 'background-color')).toBe('rgb(32, 58, 22)')
  await page.getByRole('button', { name: 'Undo', exact: true }).click()
  await saved(app).toEqual({ light: { background: '#f3e7cf', sidebar: '#16203a' } })
  await choose(app, 'Tasks', '#203a16')
  await saved(app).toMatchObject({ light: { tasks: '#203a16' } })

  await app.open('/today', 'Today')
  await expect.poll(() => css(app, 'main .task', 'background-color')).toBe('rgb(32, 58, 22)')

  // Without the app itself.
  await page.route('**/assets/*.js', (route) => route.abort())
  await page.reload()
  expect(await css(app, 'html', 'background-color')).toBe('rgb(243, 231, 207)')
  await page.unroute('**/assets/*.js')

  // The other mode follows, until it is chosen too.
  await openAdvanced(app)
  await page.getByRole('radiogroup', { name: 'Colors for' }).getByText('Dark').click()
  await expect(page.getByText('Follows light mode')).toHaveCount(3)
  expect(await css(app, 'html', 'color-scheme')).toBe('dark')
  await choose(app, 'Background', '#101820')
  await saved(app).toMatchObject({ dark: { background: '#101820' } })
  await page.keyboard.press('Escape')
  await page.getByRole('link', { name: 'Today' }).first().click()
  expect(await css(app, 'html', 'background-color')).toBe('rgb(243, 231, 207)')
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(() => css(app, 'html', 'background-color')).toBe('rgb(16, 24, 32)')

  await openAdvanced(app)
  await page.getByLabel('Back to normal: Background').click()
  await saved(app).toEqual({ light: { sidebar: '#16203a', tasks: '#203a16' } })
  await page.getByRole('button', { name: 'Everything back to normal' }).click()
  await saved(app).toEqual({})
  expect(await page.locator('html').getAttribute('style')).toBeFalsy()
})

test('warns about text that is hard to read', async ({ app }) => {
  const { page } = app
  await openAdvanced(app)
  await choose(app, 'Text', '#ffffff')
  await expect(page.getByText('This text color is hard to read')).toBeVisible()
  // Still usable.
  expect(await css(app, 'html', 'color')).not.toBe('rgb(255, 255, 255)')
  await page.getByRole('button', { name: 'Use a clearer shade' }).click()
  await expect(page.getByText('This text color is hard to read')).toHaveCount(0)
})

test('font, size and shape, and sharing a look as text', async ({ app }) => {
  const { page } = app
  await app.addTask('Water plants', { due_date: await day(app, 0) })
  await openAdvanced(app)
  const fonts = page.getByRole('radiogroup', { name: 'Font' })
  await fonts.getByText('Merriweather').click()
  await expect.poll(() => css(app, '.preview .content', 'font-family')).toContain('Merriweather Variable')
  await expect.poll(() => page.evaluate(() => [...document.fonts].some(({ family, status }) => family.includes('Merriweather') && status === 'loaded'))).toBe(true)
  await fonts.getByText('JetBrains Mono').click()
  await page.getByLabel('Text size').selectOption('large')
  await page.getByRole('radiogroup', { name: 'Tasks in lists' }).getByText('Cards').click()
  await page.getByRole('radiogroup', { name: 'Spacing' }).getByText('Roomy').click()
  await page.getByRole('radiogroup', { name: 'Corners' }).getByText('Square').click()
  const look = { font: 'mono', size: 'large', style: 'cards', density: 'roomy', corners: 'square' }
  await saved(app).toEqual(look)
  const text = await page.getByLabel('Share this look').inputValue()
  await app.open('/today', 'Today')
  // Until the server has answered this can be from just before the last changes.
  expect(await css(app, 'html', 'font-size')).toBe('16.5px')
  await expect.poll(() => css(app, 'main .task', 'border-radius')).toBe('0px')
  await expect.poll(() => css(app, 'main .task', 'padding-top')).toBe('14px')

  await openAdvanced(app)
  await page.getByRole('button', { name: 'Paper' }).click()
  await expect(page.getByRole('button', { name: 'Paper' })).toHaveAttribute('aria-pressed', 'true')
  const field = page.getByLabel('Share this look')
  await field.fill('nonsense')
  await field.press('Enter')
  await expect(page.getByText('That isn’t the text of a look')).toBeVisible()
  await field.fill(text)
  await field.press('Enter')
  await saved(app).toEqual(look)
})

test('says when an own accent goes before the color', async ({ app }) => {
  await app.open('/settings', 'Settings')
  const note = app.page.getByText('Your own accent under Advanced goes before this one')
  await expect(note).toHaveCount(0)
  await app.api('PATCH', '/me', { settings: { look: { light: { accent: '#ff5fa2' } } } })
  await app.page.reload()
  await expect(note).toBeVisible()
})
