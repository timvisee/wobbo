import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { expect, test as base } from './app'

/** A service that collects what it receives, and answers with a status. */
const test = base.extend<{ service: { url: string; events: any[]; status: number } }>({
  service: async ({}, use) => {
    const service = { url: '', events: [] as any[], status: 204 }
    const server = createServer((request, response) => {
      let body = ''
      request.on('data', (data) => (body += data))
      request.on('end', () => {
        service.events.push(JSON.parse(body))
        response.writeHead(service.status).end()
      })
    })
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
    service.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}/hook`
    await use(service)
    server.closeAllConnections()
    server.close()
  },
})

test('tells other services what happens', async ({ app, service }) => {
  const { page } = app
  await app.open('/settings/api', 'Settings')
  await page.getByRole('button', { name: 'New webhook' }).click()
  await page.getByLabel('Name').fill('Home Assistant')
  await page.getByLabel('Address').fill('ftp://example.com')
  await page.getByRole('button', { name: 'Create webhook' }).click()
  await expect(page.getByText('The address must start with http')).toBeVisible()
  await page.getByLabel('Address').fill(service.url)
  await page.getByLabel('Task changed').uncheck()
  await page.getByRole('button', { name: 'Create webhook' }).click()
  await expect(page.getByLabel('Webhook secret')).toHaveValue(/^whsec_/)
  await page.getByRole('button', { name: 'Send a test' }).click()
  await expect(page.getByText('The test arrived')).toBeVisible()

  // Done in the app, without any further steps.
  await app.quickAdd('Empty the dryer today')
  await expect.poll(() => service.events.map((event) => event.type)).toEqual(['webhook.test', 'task.added'])
  expect(service.events[1].task.content).toBe('Empty the dryer')

  // Show what fails, and send it again.
  service.status = 500
  await app.addTask('Another')
  await page.getByRole('button', { name: 'Deliveries' }).click()
  const deliveries = page.getByRole('list', { name: 'Deliveries of Home Assistant' }).getByRole('listitem')
  await expect(deliveries).toHaveCount(3)
  await expect(deliveries.first()).toContainText('Answered with status 500. Trying again soon')
  service.status = 200
  await deliveries.first().getByRole('button', { name: 'Try now' }).click()
  await expect(deliveries.first()).toContainText('Delivered')

  await page.getByLabel('Home Assistant is on').uncheck()
  await expect(page.getByLabel('Home Assistant is on')).not.toBeChecked()
  await expect.poll(async () => (await app.api('GET', '/me/webhooks')).webhooks.map((webhook: { enabled: boolean }) => webhook.enabled)).toEqual([false])
  await app.addTask('Silent')
  await page.getByRole('button', { name: 'Edit Home Assistant' }).click()
  await expect(page.getByLabel('Task changed')).not.toBeChecked()
  await page.getByLabel('Name').fill('House')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('House', { exact: true })).toBeVisible()
  expect(service.events.filter((event) => event.task?.content === 'Silent')).toEqual([])
  await page.getByRole('button', { name: 'Delete House' }).click()
  await app.sure('Delete webhook')
  await expect(page.getByText('House', { exact: true })).toHaveCount(0)
})

test('says when it was turned off', async ({ app, service }) => {
  const { page } = app
  service.status = 410
  await app.api('POST', '/me/webhooks', { name: 'Gone', url: service.url, events: ['task.added'] })
  await app.addTask('Bye')
  await expect.poll(() => service.events.length).toBe(1)
  await app.open('/settings/api', 'Settings')
  await expect(page.getByRole('main').getByRole('alert')).toContainText('Turned off as the other side wants no more events')
  await expect(page.getByLabel('Gone is on')).not.toBeChecked()
})
