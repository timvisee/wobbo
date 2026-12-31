import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { expect, test as base } from './app'

/** Acts as ntfy, and as the push service of a browser. */
const test = base.extend<{ service: { url: string; got: { path: string; body: string }[]; status: number } }>({
  service: async ({}, use) => {
    const service = { url: '', got: [] as { path: string; body: string }[], status: 200 }
    const server = createServer((request, response) => {
      let body = ''
      request.on('data', (data) => (body += data))
      request.on('end', () => {
        service.got.push({ path: request.url!, body })
        response.writeHead(service.status).end()
      })
    })
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
    service.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
    await use(service)
    server.closeAllConnections()
    server.close()
  },
})

test('sends notifications to ntfy', async ({ app, service }) => {
  const { page } = app
  await app.open('/settings', 'Settings')
  await expect(page.getByText('Tell me when')).toHaveCount(0)
  await page.getByRole('button', { name: 'Set up ntfy' }).click()
  await page.getByLabel('Topic address').fill(service.url)
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('The address must end with a topic')).toBeVisible()
  await page.getByLabel('Topic address').fill(service.url + '/my-tasks')
  await page.getByRole('button', { name: 'Save' }).click()
  await page.getByRole('button', { name: 'Send a test' }).click()
  await expect(page.getByText('it should arrive any moment')).toBeVisible()
  expect(JSON.parse(service.got[0].body)).toMatchObject({ topic: 'my-tasks', title: 'It works' })

  service.status = 403
  await page.getByRole('button', { name: 'Send a test' }).click()
  await expect(page.getByText("The last one didn’t arrive. Answered with status 403.")).toBeVisible()

  await expect(page.getByLabel('A task is due')).toBeChecked()
  await page.getByLabel('Someone comments on my tasks').check()
  await app.saved(({ user }) => user.settings.notify_comments).toBe(true)

  await page.getByRole('button', { name: 'Change ntfy' }).click()
  await page.getByRole('button', { name: 'Stop using ntfy' }).click()
  await expect(page.getByRole('button', { name: 'Set up ntfy' })).toBeVisible()
  await expect(page.getByText('Tell me when')).toHaveCount(0)
})

test('pushes notifications to this browser', async ({ app, service, browserName }) => {
  test.skip(browserName !== 'chromium', 'The others have no service for this in tests')
  // Waits for the next minute.
  test.setTimeout(100_000)
  const { page } = app
  // The real service of the browser can't be used in a test. This is the example of RFC 8291.
  await page.addInitScript((endpoint) => {
    const keys = { p256dh: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4', auth: 'BTBZMqHH6r4Tts7J_aSIgg' }
    // Always denied in the browser that tests use.
    Object.defineProperty(Notification, 'permission', { get: () => 'granted' })
    PushManager.prototype.getSubscription = async () => null
    PushManager.prototype.subscribe = async (options) => {
      if (!options?.applicationServerKey) throw new Error('There is no key')
      return { toJSON: () => ({ endpoint, keys }) } as unknown as PushSubscription
    }
  }, service.url + '/browser')
  await app.open('/settings', 'Settings')
  await page.getByLabel('On this device').check()
  await expect(page.getByText('Also when Wobbo is closed')).toBeVisible()
  await expect(page.getByLabel('A task is due')).toBeChecked()

  // The server really has it, and stops when asked.
  const status = () => app.api('GET', '/me/notifications')
  expect((await status()).browsers).toBe(1)
  // In the timezone of the browser, which can be another one than where the tests run.
  const due = await page.evaluate(() => {
    const at = new Date(Date.now() + 60_000)
    const two = (value: number) => String(value).padStart(2, '0')
    return { due_date: `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`, due_time: `${two(at.getHours())}:${two(at.getMinutes())}` }
  })
  await app.addTask('Water plants', due)
  await expect.poll(() => service.got.map(({ path }) => path), { timeout: 70_000 }).toEqual(['/browser'])
  await page.getByLabel('On this device').uncheck()
  await expect.poll(async () => (await status()).browsers).toBe(0)
})

test('answers a notification without opening the app', async ({ app, browserName }) => {
  test.skip(browserName !== 'chromium', 'Tests can only reach the service worker there')
  const { page } = app
  const { id } = await app.addTask('Water plants', { due_date: '2026-01-05', due_time: '09:00', recurrence: 'FREQ=DAILY' })
  const context = page.context()
  const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'))
  // Tests can't get permission to show these.
  await worker.evaluate(() => {
    const scope = self as unknown as { registration: ServiceWorkerRegistration; shown: unknown[] }
    scope.shown = []
    scope.registration.showNotification = async (title, options) => void scope.shown.push({ title, ...options })
  })
  const shown = () => worker.evaluate(() => (self as unknown as { shown: { title: string; body: string; actions: { title: string }[] }[] }).shown.splice(0))
  const push = (data: object) => worker.evaluate((data) => self.dispatchEvent(new (self as unknown as { PushEvent: new (type: string, options: object) => Event }).PushEvent('push', { data: JSON.stringify(data) })), data)
  const answer = (action: string) => worker.evaluate(([action, id]) => (self as unknown as { answer: (action: string, shown: object) => Promise<void> }).answer(action, { title: 'Water plants', body: '9:00', tag: id, data: { task: id, due: '2026-01-05T09:00' } }), [action, id])

  await push({ title: 'Water plants', body: '9:00', tag: id, task: id, due: '2026-01-05T09:00', page: '/today' })
  await expect.poll(async () => (await shown()).map(({ actions }) => actions.map(({ title }) => title))).toEqual([['Done', 'In an hour']])
  await answer('later')
  expect(await shown()).toEqual([])

  // Another tap for the same day does nothing.
  await answer('done')
  await answer('done')
  expect(await shown()).toEqual([])
  const task = async () => (await app.api('GET', '/state')).tasks.find((task: { id: string }) => task.id === id)
  const tomorrow = await page.evaluate(() => { const date = new Date(); date.setDate(date.getDate() + 1); return date.toLocaleDateString('sv') })
  expect([tomorrow, await page.evaluate(() => new Date().toLocaleDateString('sv'))]).toContain((await task()).due_date)

  // The browser moves to another address while the app is closed.
  await worker.evaluate(() => {
    const keys = { p256dh: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4', auth: 'BTBZMqHH6r4Tts7J_aSIgg' }
    return (self as unknown as { renew: (event: object) => Promise<void> }).renew({ newSubscription: { toJSON: () => ({ endpoint: 'https://push.example.com/new', keys }) } })
  })
  expect((await app.api('GET', '/me/notifications')).browsers).toBe(1)

  // It comes back when that didn't work.
  await worker.evaluate(() => { self.fetch = async () => { throw new TypeError('offline') } })
  await answer('later')
  expect((await shown())[0].body).toBe("9:00\nThat didn't work, as there is no connection.")
})

test('chooses when to be told', async ({ app, service }) => {
  const { page } = app
  await app.api('PUT', '/me/notifications/ntfy', { url: service.url + '/my-tasks' })
  await app.open('/settings', 'Settings')
  await page.getByLabel('When to remind').selectOption('An hour before')
  await app.saved(({ user }) => user.settings.notify_before).toBe(60)
  await expect(page.getByLabel('Time of the overview')).toHaveCount(0)
  await page.getByRole('checkbox', { name: 'My day starts' }).check()
  await expect(page.getByLabel('Time of the overview')).toHaveValue('08:00')
  await page.getByLabel('Time of the overview').fill('07:15')
  await page.getByLabel('Time of the overview').blur()
  await app.saved(({ user }) => user.settings.notify_overview_at).toBe('07:15')
  await page.reload()
  await expect(page.getByLabel('When to remind')).toHaveValue('60')
  await page.getByRole('checkbox', { name: 'A task is due' }).uncheck()
  await expect(page.getByLabel('When to remind')).toHaveCount(0)
})

test('the link in emails leads to the reminders', async ({ app }) => {
  await app.open('/settings#reminders', 'Settings')
  await expect(app.page.getByRole('heading', { name: 'Reminders', exact: true })).toBeFocused()
})
