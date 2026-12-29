import http from 'node:http'
import type { Socket } from 'node:net'
import { App, expect, newPerson, test as base } from './app'

/** Sits between browser and server, to break the connection in several ways. */
class Proxy {
  mode: 'up' | 'dead' | 'not found' | 'lossy' = 'up'
  private sockets = new Set<Socket>()
  private server: http.Server
  url = ''

  constructor(target: string) {
    const { port } = new URL(target)
    this.server = http.createServer((request, response) => {
      if (this.mode === 'dead') return request.socket.destroy()
      if (this.mode === 'not found') return response.writeHead(404, { 'content-type': 'text/plain' }).end('404 page not found')
      // The server gets the request, but the browser never hears back.
      const lose = this.mode === 'lossy' && request.method !== 'GET'
      const upstream = http.request({ host: '127.0.0.1', port, path: request.url, method: request.method, headers: request.headers }, (answer) => {
        if (lose) return void answer.resume().on('end', () => request.socket.destroy())
        response.writeHead(answer.statusCode!, answer.headers)
        answer.pipe(response)
        response.on('close', () => answer.destroy())
      })
      upstream.on('error', () => response.destroy())
      request.pipe(upstream)
    })
    this.server.on('connection', (socket) => { this.sockets.add(socket); socket.on('close', () => this.sockets.delete(socket)) })
  }
  start = () => new Promise<void>((done) => this.server.listen(0, '127.0.0.1', () => { this.url = `http://localhost:${(this.server.address() as { port: number }).port}`; done() }))
  stop = () => { this.server.closeAllConnections(); this.server.close() }
  set(mode: Proxy['mode']) {
    this.mode = mode
    if (mode !== 'up') for (const socket of this.sockets) socket.destroy()
  }
}

const test = base.extend<{ connection: Proxy; app: App }>({
  connection: async ({ server }, use) => {
    const proxy = new Proxy(server.url)
    await proxy.start()
    await use(proxy)
    proxy.stop()
  },
  app: async ({ page, connection }, use) => {
    const app = new App(page, connection.url)
    page.on('dialog', (dialog) => dialog.accept().catch(() => {}))
    await app.signUp()
    await use(app)
  },
})
const isOffline = (app: App) => expect(app.page.getByText('Offline.')).toBeVisible({ timeout: 12_000 })
const isOnline = (app: App) => expect(app.page.getByText('Offline.')).toHaveCount(0, { timeout: 12_000 })
/** Waits until the app is stored in the browser. */
const isStored = (app: App) => expect.poll(() => app.page.evaluate(async () => (await (await caches.open('app')).keys()).length)).toBeGreaterThanOrEqual(5)

test('works without a server, and catches up exactly once', async ({ app, connection, browserName }) => {
  test.setTimeout(70_000)
  const { page } = app
  await app.quickAdd('Water plants every day', 'Read book today')
  await app.saved((state) => state.tasks.length).toBe(2)
  await isStored(app)
  const tab = new App(await page.context().newPage(), app.url)
  await tab.page.goto(app.url)
  await expect(tab.row('Read book')).toBeVisible()

  connection.set('not found')
  await isOffline(app)
  await page.getByLabel('Complete Water plants').click()
  await expect(page.getByText('next up Tomorrow')).toBeVisible()
  await page.getByLabel('Complete Read book').click()
  await page.getByRole('button', { name: 'New project' }).click()
  await app.dialog.getByLabel('Name').fill('Garden')
  await page.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('heading', { name: 'Garden' })).toBeVisible()
  await app.quickAdd('Mow lawn tomorrow p1 @out')
  await app.nameOf('Mow lawn').click()
  await app.dialog.getByLabel('Comment', { exact: true }).fill('Ask neighbor')
  await page.keyboard.press('Enter')
  await expect(app.dialog.getByText('Ask neighbor')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(tab.page.getByRole('link', { name: 'Garden' })).toBeVisible()
  await tab.page.close()

  if (browserName !== 'webkit') { // Its test version doesn't reload from a service worker when the server is gone.
    connection.set('dead')
    await page.reload()
    await expect(app.row('Mow lawn')).toBeVisible()
    await expect(page.getByText(/5 changes are saved/)).toBeVisible()
  }
  connection.set('lossy')
  await page.waitForTimeout(5_600)
  connection.set('up')
  await isOnline(app)
  await app.saved((state) => state.tasks.map((task) => task.content).sort()).toEqual(['Mow lawn', 'Water plants'])
  expect((await app.state()).projects).toHaveLength(2)
  expect(await app.task('Mow lawn')).toMatchObject({ comment_count: 1, priority: 1, due_date: (await app.task('Water plants'))!.due_date })
})

test('keeps tasks when their project was deleted meanwhile', async ({ app, connection, server, browser }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  await app.open('/project/' + project.id, 'Garden')
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Plant tulips')
  const other = await newPerson(browser, server.url)
  await other.page.goto(server.url)
  await other.signIn()
  await other.api('DELETE', '/projects/' + project.id)
  connection.set('up')
  await expect(page.getByText(/Plant tulips.* was added to your inbox/)).toBeVisible({ timeout: 12_000 })
  await app.savedTask('Plant tulips').not.toBeNull()
  await other.page.context().close()
})

test('changes wait when the session ended, and signing out clears the device', async ({ app, connection }) => {
  const { page } = app
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Survive login #inbox')
  await page.context().clearCookies()
  connection.set('up')
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible({ timeout: 12_000 })
  await app.signIn()
  await app.savedTask('Survive login').not.toBeNull()
  await page.getByRole('button', { name: /^Anna/ }).first().click()
  await page.getByRole('button', { name: 'Sign out', exact: true }).first().click()
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible()
  expect(await page.evaluate(() => new Promise((done) => {
    const open = indexedDB.open('wobbo')
    open.onsuccess = () => {
      const transaction = open.result.transaction(['values', 'changes'])
      const counts = ['values', 'changes'].map((store) => transaction.objectStore(store).count())
      transaction.oncomplete = () => done(counts.map((count) => count.result))
    }
  }))).toEqual([0, 0])
})
