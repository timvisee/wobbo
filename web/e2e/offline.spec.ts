import http from 'node:http'
import type { Socket } from 'node:net'
import { App, expect, newPerson, test as base } from './app'

/** Sits between browser and server, to break the connection in several ways. */
class Proxy {
  mode: 'up' | 'dead' | 'not found' | 'lossy' | 'failing' = 'up'
  private sockets = new Set<Socket>()
  private server: http.Server
  url = ''

  constructor(target: string) {
    const { port } = new URL(target)
    this.server = http.createServer((request, response) => {
      if (this.mode === 'dead') return request.socket.destroy()
      if (this.mode === 'not found') return response.writeHead(404, { 'content-type': 'text/plain' }).end('404 page not found')
      if (this.mode === 'failing' && request.method !== 'GET') return response.writeHead(500, { 'x-wobbo': '1', 'content-type': 'application/json' }).end('{"error":"Disk full"}')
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
    // The app shares this right after signing in.
    await app.saved((state) => state.user.settings?.timezone).toBeTruthy()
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

test('never drops changes when the server keeps failing', async ({ app, connection }) => {
  test.setTimeout(60_000)
  const { page } = app
  connection.set('failing')
  await app.quickAdd('One', 'Two', 'Three')
  await expect(page.getByText('The server has a problem.')).toBeVisible({ timeout: 12_000 })
  // Every sign of life leads to another attempt.
  for (let i = 0; i < 6; i++) await page.evaluate(() => dispatchEvent(new Event('online'))).then(() => page.waitForTimeout(250))
  await expect(page.getByText('3 changes are saved')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Skip “One”' })).toBeVisible()
  connection.set('up')
  await page.evaluate(() => dispatchEvent(new Event('online')))
  await app.saved((state) => state.tasks.map((task) => task.content).sort()).toEqual(['One', 'Three', 'Two'])
  await expect(page.getByText('The server has a problem.')).toHaveCount(0)
})

test('can skip a change that the server fails on', async ({ app, connection }) => {
  const { page } = app
  connection.set('failing')
  await app.quickAdd('Poison', 'Fine')
  for (let i = 0; i < 6; i++) await page.evaluate(() => dispatchEvent(new Event('online'))).then(() => page.waitForTimeout(250))
  await page.getByRole('button', { name: 'Skip “Poison”' }).click()
  await expect(page.getByText(/Couldn't save “Poison”/)).toBeVisible()
  connection.set('up')
  await page.evaluate(() => dispatchEvent(new Event('online')))
  await app.savedTask('Fine').not.toBeNull()
  expect(await app.task('Poison')).toBeUndefined()
  // Stays until it is dismissed.
  await page.reload()
  await page.getByRole('button', { name: 'Dismiss' }).click()
  await expect(page.getByText(/Couldn't save/)).toHaveCount(0)
})

test('keeps changes when they can not be stored', async ({ app, connection }) => {
  const { page } = app
  await page.evaluate(() => {
    const transaction = IDBDatabase.prototype.transaction
    IDBDatabase.prototype.transaction = function (stores, mode, ...rest) {
      if (mode === 'readwrite') throw new DOMException('Full', 'QuotaExceededError')
      return transaction.call(this, stores, mode, ...rest)
    }
  })
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Parent', 'Second')
  await expect(page.getByText('2 changes are saved')).toBeVisible()
  connection.set('up')
  await isOnline(app)
  await app.saved((state) => state.tasks.map((task) => task.content).sort()).toEqual(['Parent', 'Second'])
  expect(await page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('change:')))).toEqual([])
})

test('only leaves out the person when they left the project meanwhile', async ({ app, connection, server, browser }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  const invite = await app.api('POST', `/projects/${project.id}/invites`, {})
  const ben = await newPerson(browser, server.url)
  await ben.signUp('Ben', 'ben@example.com', '/invite/' + invite.token).catch(() => {})
  await expect.poll(async () => (await app.state()).members[project.id].length).toBe(2)
  await app.open('/project/' + project.id, 'Garden')
  await expect(page.getByLabel('People in this project')).toBeVisible()
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Rake leaves +Ben')
  const { id } = await ben.api('GET', '/state').then((state) => state.user)
  await ben.api('DELETE', `/projects/${project.id}/members/${id}`)
  connection.set('up')
  await expect(page.getByText(/Rake leaves.* was added without assigning it/)).toBeVisible({ timeout: 12_000 })
  expect(await app.task('Rake leaves')).toMatchObject({ project_id: project.id, assignee_id: null })
  await ben.page.context().close()
})

test('says so when a page was not loaded before', async ({ app, connection }) => {
  const { page } = app
  connection.set('dead')
  await isOffline(app)
  await page.getByRole('link', { name: 'Trash' }).click()
  await expect(page.getByText('Not available right now')).toBeVisible()
  await page.getByRole('link', { name: 'Completed' }).click()
  await expect(page.getByText('Not available right now')).toBeVisible()
})

test('keeps what a guest does without a connection', async ({ app, connection, browser }) => {
  const { id } = await app.api('POST', '/projects', { name: 'Groceries', color: 'teal', layout: 'list' })
  await app.addTask('Milk', { project_id: id })
  const link = await app.api('POST', `/projects/${id}/links`, { name: 'Neighbors', view: true, add: true, complete: true })
  const { page: guest } = await newPerson(browser, connection.url)
  await guest.goto(`${connection.url}/shared/${link.token}`)
  await expect(guest.getByText('Milk', { exact: true })).toBeVisible()
  connection.set('dead')
  await expect(guest.getByText('No connection')).toBeVisible()
  await guest.getByRole('button', { name: 'Check off Milk' }).click()
  await guest.getByLabel('Task name').fill('Bread')
  await guest.keyboard.press('Enter')
  await expect(guest.getByText('2 changes are waiting')).toBeVisible()
  await expect(guest.getByText('Bread', { exact: true })).toBeVisible()
  // The server gets these, without the guest hearing about it.
  connection.set('lossy')
  await app.page.waitForTimeout(4000)
  connection.set('up')
  await expect(guest.getByText('No connection')).toHaveCount(0, { timeout: 30_000 })
  const names = async () => (await app.state()).tasks.map(({ content }) => content)
  await expect.poll(names, { timeout: 15_000 }).toEqual(['Bread'])
  await expect(guest.getByText('Bread', { exact: true })).toHaveCount(1)
  await expect(guest.getByRole('button', { name: 'Uncheck Milk' })).toBeVisible()
  await guest.context().close()
})
