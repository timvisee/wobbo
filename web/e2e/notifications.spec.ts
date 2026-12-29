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
  await page.getByLabel('Address of the topic').fill(service.url)
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('The address must end with a topic')).toBeVisible()
  await page.getByLabel('Address of the topic').fill(service.url + '/my-tasks')
  await page.getByRole('button', { name: 'Save' }).click()
  await page.getByRole('button', { name: 'Send a test' }).click()
  await expect(page.getByText('it should arrive any moment')).toBeVisible()
  expect(JSON.parse(service.got[0].body)).toMatchObject({ topic: 'my-tasks', title: 'It works' })

  service.status = 403
  await page.getByRole('button', { name: 'Send a test' }).click()
  await expect(page.getByText("The last one didn't arrive. Answered with status 403.")).toBeVisible()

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
  const now = new Date(Date.now() + 60_000)
  const two = (value: number) => String(value).padStart(2, '0')
  await app.addTask('Water plants', { due_date: `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`, due_time: `${two(now.getHours())}:${two(now.getMinutes())}` })
  await expect.poll(() => service.got.map(({ path }) => path), { timeout: 70_000 }).toEqual(['/browser'])
  await page.getByLabel('On this device').uncheck()
  await expect.poll(async () => (await status()).browsers).toBe(0)
})
