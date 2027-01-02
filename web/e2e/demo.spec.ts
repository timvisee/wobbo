// Demo mode, where visitors open an account for a while.
import { createHash } from 'node:crypto'
import { App, expect, startServer, test as base } from './app'

const test = base.extend<{ demo: { url: string } }>({
  demo: async ({ browser }, use) => {
    const server = await startServer({ WOBBO_DEMO: 'true', WOBBO_HIDE_SIGN_IN: 'true' })
    const context = await browser.newContext()
    // Nobody can open a demo before there is an administrator.
    await new App(await context.newPage(), server.url).signUp('Admin', 'admin@example.com')
    await context.close()
    await use(server)
    await server.stop()
  },
})

test('opens a demo, uses it on another device and deletes it', async ({ page, browser, demo }) => {
  await page.goto(demo.url)
  await expect(page.getByLabel('Password')).toHaveCount(0)
  await page.getByLabel('What should I call you?').fill('Eva')
  await page.getByRole('button', { name: 'Open a demo account' }).click()
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await expect(page.locator('main').getByText('Have a look around').first()).toBeVisible()

  // There is no password or email to change.
  await page.goto(demo.url + '/settings/account')
  await expect(page.getByRole('heading', { name: 'Use this demo on another device' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Password' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Show a code' }).click()
  const code = (await page.locator('dd .code').textContent())!
  const email = (await page.locator('dd code').first().textContent())!

  const other = await browser.newContext()
  const phone = await other.newPage()
  await phone.goto(`${demo.url}/#demo=${encodeURIComponent(email)}&code=${code}`)
  await expect(phone.getByLabel('Sign-in code')).toHaveValue(code)
  expect(phone.url()).not.toContain(code)
  await phone.getByRole('button', { name: 'Open my demo' }).click()
  await expect(phone.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()

  await page.getByRole('button', { name: /Demo · 23h left/ }).click()
  await page.getByRole('button', { name: 'Delete now' }).click()
  await page.locator('dialog[open]').getByRole('button', { name: 'Delete demo' }).click()
  await expect(page.getByRole('button', { name: 'Open a demo account' })).toBeVisible()
  await expect(phone.getByRole('button', { name: 'Open a demo account' })).toBeVisible()
  await other.close()
})

test('lets an administrator in, who keeps an account', async ({ page, browser, demo }) => {
  const visitor = await (await browser.newContext()).newPage()
  await visitor.goto(demo.url)
  await visitor.getByLabel('What should I call you?').fill('Eva')
  await visitor.getByRole('button', { name: 'Open a demo account' }).click()
  await expect(visitor.getByRole('button', { name: /Demo ·/ })).toBeVisible()

  await page.goto(demo.url + '/?sign-in')
  await new App(page, demo.url).signIn('admin@example.com')
  await page.goto(demo.url + '/admin/people')
  await page.getByLabel('Which').selectOption('Demo accounts')
  await page.getByRole('button', { name: 'Actions for Eva' }).click()
  await page.getByRole('button', { name: 'Make regular account…' }).click()
  await page.getByLabel('Their email address').fill('eva@example.com')
  await page.getByRole('button', { name: 'Make regular account', exact: true }).click()
  const link = await page.locator('dialog[open] input[readonly]').inputValue()
  expect(link).toContain('/reset/')
  await expect(visitor.getByRole('button', { name: /Demo ·/ })).toHaveCount(0)
  await visitor.context().close()
})

test('warns visitors of a page that someone made in a demo', async ({ page, browser, demo }) => {
  await page.goto(demo.url)
  await page.getByRole('button', { name: 'Open a demo account' }).click()
  const app = new App(page, demo.url)
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  const { projects } = await app.state()
  const groceries = projects.find(({ name }) => name === 'Groceries')!
  const { token } = await app.api('POST', `/projects/${groceries.id}/links`, { name: 'Groceries', view: true, add: true, change: false, complete: false })
  const guest = await (await browser.newContext()).newPage()
  await guest.goto(`${demo.url}/shared/${token}`)
  await expect(guest.getByText('Someone trying out Wobbo made this page')).toBeVisible()
  await guest.context().close()
})

test('opens a demo for the phone apps too', async ({ page, demo }) => {
  const query = new URLSearchParams({ challenge: createHash('sha256').update('a secret that only the app knows').digest('base64url'), state: 'abc', device: 'Pixel 9' })
  await page.goto(`${demo.url}/connect-app?${query}`)
  await page.getByLabel('What should I call you?').fill('Eva')
  await page.getByRole('button', { name: 'Open a demo account' }).click()
  await expect(page.getByText('Use Wobbo on Pixel 9 as Eva?')).toBeVisible()
})

test('scrolls to the end of the sign-in page on small screens', async ({ page, demo }) => {
  for (const [width, height] of [[320, 480], [568, 320], [844, 390]]) {
    await page.setViewportSize({ width, height })
    await page.goto(demo.url + '/?sign-in')
    const last = page.getByRole('button', { name: 'Forgot your password?' })
    await expect(last).not.toBeInViewport()
    // The page can still grow while it loads.
    await expect(async () => {
      await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight))
      await expect(last).toBeInViewport({ ratio: 1, timeout: 500 })
    }).toPass()
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
  }
})

test('shows a code right away when asked for, and deletes from the settings', async ({ page, demo }) => {
  await page.goto(demo.url)
  await page.getByRole('button', { name: 'Open a demo account' }).click()
  await page.getByRole('button', { name: /Demo ·/ }).click()
  await page.getByRole('link', { name: 'Use it on another device' }).click()
  await expect(page.locator('dd .code')).toHaveText(/^\w{4}-\w{4}$/)
  // Also when it's open already.
  await page.getByRole('button', { name: /Demo ·/ }).click()
  await page.getByRole('link', { name: 'Use it on another device' }).click()
  await expect(page.getByRole('heading', { name: 'Use this demo on another device' })).toBeInViewport()

  await page.goto(demo.url + '/settings/templates')
  await expect(page.getByText('Weekend away')).toBeVisible()
  await page.goto(demo.url + '/settings/account')
  await page.getByRole('button', { name: 'Delete my account…' }).click()
  // Without typing the address.
  await page.locator('dialog[open]').getByRole('button', { name: 'Delete demo' }).click()
  await expect(page.getByRole('button', { name: 'Open a demo account' })).toBeVisible()
})

test('the first click selects the name, to type over it', async ({ page, demo }) => {
  await page.goto(demo.url)
  const name = page.getByLabel('What should I call you?')
  await expect(name).toHaveValue(/\w+ \w+/)
  const selected = () => name.evaluate((field: HTMLInputElement) => field.selectionEnd! - field.selectionStart!)
  await name.click()
  await page.keyboard.type('Eva')
  await expect(name).toHaveValue('Eva')
  // Another click puts the cursor there.
  await name.click()
  expect(await selected()).toBe(0)
})

test('a task in the examples goes to planning the day', async ({ page, demo }) => {
  await page.goto(demo.url)
  await page.getByRole('button', { name: 'Open a demo account' }).click()
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  await page.getByText('Have a look around').first().click()
  // Right here, not next to it.
  await page.getByRole('link', { name: 'Plan your day', exact: true }).click()
  await expect(page).toHaveURL(demo.url + '/plan')
  expect(page.context().pages()).toHaveLength(1)
})
