// Continuing in the Android app. There is none here, so this only looks at what the page does.
import { createHash } from 'node:crypto'
import { day, expect, newPerson, App, test as base } from './app'

const AGENT = 'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Mobile Safari/537.36'
const test = base.extend<{ phone: App }>({
  phone: async ({ browser, server }, use) => {
    const { page } = await newPerson(browser, server.url, { viewport: { width: 390, height: 780 }, userAgent: AGENT, locale: 'en-US', timezoneId: 'Europe/Amsterdam' })
    // Remember which apps it would open.
    await page.addInitScript(() => {
      const { navigation } = window as unknown as { navigation: EventTarget }
      navigation.addEventListener('navigate', (event) => {
        const { url } = (event as unknown as { destination: { url: string } }).destination
        if (!url.startsWith('com.timvisee.wobbo:')) return
        sessionStorage.setItem('test-links', `${sessionStorage.getItem('test-links') ?? ''}${url}\n`)
        if (localStorage.getItem('test-app')) setTimeout(() => {
          for (const hidden of [true, false]) {
            Object.defineProperty(document, 'hidden', { value: hidden, configurable: true })
            document.dispatchEvent(new Event('visibilitychange'))
          }
        }, 50)
      })
    })
    const phone = new App(page, server.url)
    await phone.signUp()
    await use(phone)
    await page.context().close()
  },
})
test.skip(({ browserName }) => browserName !== 'chromium', 'only there links can be seen')

const links = (app: App) => app.page.evaluate(() => (sessionStorage.getItem('test-links') ?? '').split('\n').filter(Boolean))
const choose = async (app: App, name: string) => {
  await app.open('/settings', 'Settings')
  await app.page.getByLabel('Open pages in the app').selectOption(name)
}
const bar = (app: App) => app.page.getByRole('region', { name: 'Wobbo app' })

test('offers the app once it is known, and by itself for who wants that', async ({ phone }) => {
  const { page } = phone
  const { id } = await phone.addTask('Milk', { due_date: await day(phone, 0) })
  await phone.open('/today', 'Today')
  await expect(bar(phone)).toHaveCount(0)

  // Signing in to the app shows that it's there. This tab belongs to that.
  await page.evaluate(() => localStorage.setItem('test-app', 'yes'))
  await page.goto(`${phone.url}/connect-app?challenge=${createHash('sha256').update('secret').digest('base64url')}&state=abc`)
  await page.getByRole('button', { name: 'Continue to the app' }).click()
  await expect(page.getByRole('link', { name: 'Open the app' })).toBeVisible()
  await page.evaluate(() => sessionStorage.clear())

  await page.goto(`${phone.url}/today?task=${id}`)
  const above = phone.dialog.getByRole('region', { name: 'Wobbo app' })
  await expect(above).toBeVisible()
  await expect(above.getByRole('button', { name: 'Always' })).toHaveCount(0)
  await above.getByRole('button', { name: 'Open in the app' }).click()
  await expect.poll(async () => new URL((await links(phone))[0] ?? 'a:').searchParams.get('page')).toBe(`/task/${id}`)
  expect(new URL((await links(phone))[0]).searchParams.get('server')).toBe(phone.url)

  // Not each time that someone opens a task.
  await phone.dialog.getByRole('button', { name: 'Close' }).first().click()
  await phone.row('Milk').click()
  await expect(phone.dialog).toBeVisible()
  await expect(above).toHaveCount(0)
  await page.goBack()
  await expect(phone.dialog).toHaveCount(0)

  // It worked, so now there is more to choose.
  await bar(phone).getByRole('button', { name: 'Always' }).click()
  await expect.poll(async () => (await links(phone)).length).toBe(2)
  await page.goto(`${phone.url}/upcoming`)
  await expect.poll(async () => (await links(phone)).length).toBe(3)
  // Someone who reloads, or comes from the app, wants to be here.
  await page.reload()
  await expect(bar(phone)).toBeVisible()
  await page.goto(`${phone.url}/inbox?from=app`)
  await expect(page.getByRole('heading', { name: 'Inbox', exact: true })).toBeVisible()
  expect(new URL(page.url()).search).toBe('')
  await expect(bar(phone)).toHaveCount(0)
  expect(await links(phone)).toHaveLength(3)
})

test('the offer can be dismissed, and turned on again', async ({ phone }) => {
  const { page } = phone
  await choose(phone, 'Show banner')
  // Not for what only the website has.
  await expect(bar(phone)).toHaveCount(0)
  await phone.open('/today', 'Today')
  await bar(phone).getByRole('button', { name: 'Don’t ask again' }).click()
  await expect(bar(phone)).toHaveCount(0)
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Today' })).toBeVisible()
  await expect(bar(phone)).toHaveCount(0)
  await choose(phone, 'Show banner')
  await phone.open('/today', 'Today')
  await expect(bar(phone)).toBeVisible()

  // The app is gone. The first time could be the browser asking something.
  await bar(phone).getByRole('button', { name: 'Open in the app' }).click()
  await expect(page.getByText('Is it still on this device?')).toBeVisible()
  await bar(phone).getByRole('button', { name: 'Open in the app' }).click()
  await expect(page.getByText('so this won’t ask again')).toBeVisible()
  await expect(bar(phone)).toHaveCount(0)
})

test('there is nothing about it on other devices', async ({ app }) => {
  await app.open('/settings', 'Settings')
  await expect(app.page.getByLabel('Open pages in the app')).toHaveCount(0)
})
