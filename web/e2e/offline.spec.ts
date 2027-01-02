import http from 'node:http'
import type { Socket } from 'node:net'
import type { Page } from '@playwright/test'
import { App, expect, newPerson, takePort, test as base } from './app'

/** Sits between browser and server, to break the connection in several ways. */
class Proxy {
  mode: 'up' | 'dead' | 'not found' | 'lossy' | 'failing' | 'portal' = 'up'
  /** Requests with this are refused by something else than our server. */
  refuse?: RegExp
  /** Makes another version of the page. */
  html?: (html: string) => string
  /** Files that don't exist anymore. */
  gone?: RegExp
  /** Sends the answers to these little by little, for this long in total. */
  slow?: { path: RegExp; ms: number }
  /** Sends everyone to the login page of something in between. */
  login?: string
  private sockets = new Set<Socket>()
  private server: http.Server
  url = ''

  constructor(target: string) {
    const { port } = new URL(target)
    this.server = http.createServer((request, response) => {
      if (this.mode === 'dead') return request.socket.destroy()
      if (this.login && !request.url!.startsWith('/assets/')) return response.writeHead(302, { location: this.login }).end()
      if (this.mode === 'not found') return response.writeHead(404, { 'content-type': 'text/plain' }).end('404 page not found')
      if (this.mode === 'failing' && request.method !== 'GET') return response.writeHead(500, { 'x-wobbo': '1', 'content-type': 'application/json' }).end('{"error":"Disk full"}')
      if (this.gone?.test(request.url!)) return response.writeHead(404).end()
      if (this.mode === 'portal') return response.writeHead(200, { 'content-type': 'text/html' }).end('<h1>Accept the terms</h1>')
      if (this.html && /^\/assets\/\d\.js$/.test(request.url!)) return response.writeHead(200, { 'content-type': 'text/javascript' }).end()
      // The server gets the request, but the browser never hears back.
      const lose = this.mode === 'lossy' && request.method !== 'GET'
      const upstream = http.request({ host: '127.0.0.1', port, path: request.url, method: request.method, headers: { ...request.headers, ...((this.html || this.slow) && { 'accept-encoding': 'identity' }) } }, (answer) => {
        if (lose) return void answer.resume().on('end', () => request.socket.destroy())
        if (this.html && answer.headers['content-type']?.includes('html')) {
          let html = ''
          answer.setEncoding('utf8').on('data', (data) => (html += data)).on('end', () => response.writeHead(200, { 'content-type': 'text/html' }).end(this.html!(html)))
          return
        }
        response.writeHead(answer.statusCode!, answer.headers)
        if (this.slow?.path.test(request.url!)) {
          const chunks: Buffer[] = []
          const steps = this.slow.ms / 1000
          return void answer.on('data', (data) => chunks.push(data)).on('end', async () => {
            const all = Buffer.concat(chunks), size = Math.ceil(all.length / steps)
            for (let i = 0; i < steps && !response.destroyed; i++) {
              response.write(all.subarray(i * size, (i + 1) * size))
              await new Promise((done) => setTimeout(done, 1000))
            }
            response.end()
          })
        }
        answer.pipe(response)
        response.on('close', () => answer.destroy())
      })
      upstream.on('error', () => { if (!response.headersSent && !this.refuse) response.destroy() })
      if (!this.refuse || request.method === 'GET') return void request.pipe(upstream)
      let body = ''
      request.on('data', (data) => (body += data)).on('end', () => {
        if (!this.refuse?.test(body)) return upstream.end(body)
        upstream.on('error', () => {}).destroy()
        response.writeHead(413, { 'content-type': 'text/html' }).end('<h1>Too large</h1>')
      })
    })
    this.server.on('connection', (socket) => { this.sockets.add(socket); socket.on('close', () => this.sockets.delete(socket)) })
  }
  private release = async () => {}
  async start() {
    const { port, release } = await takePort()
    this.release = release
    await new Promise<void>((done) => this.server.listen(port, '127.0.0.1', done))
    this.url = `http://localhost:${port}`
  }
  stop() {
    this.server.closeAllConnections()
    this.server.close()
    return this.release()
  }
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
    await proxy.stop()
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
const isStored = (app: App) => expect.poll(() => app.page.evaluate(async () => !!(await (await caches.open('app')).match('/'))), { timeout: 15_000 }).toBe(true)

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
  await expect(app.dialog).toHaveCount(0)
  await expect(page).not.toHaveURL(/task=/)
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
  // When the second attempt got lost too, the next one takes ten seconds.
  await expect.poll(async () => (await app.state()).tasks.map((task) => task.content).sort(), { timeout: 16_000 }).toEqual(['Mow lawn', 'Water plants'])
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
  await app.sure('Skip change')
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
  await isStored(app)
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

test('copes with broken data on the device, and stores changes only once', async ({ app, connection }) => {
  const { page } = app
  await isStored(app)
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Stored')
  await expect(page.getByText('1 change is saved')).toBeVisible()
  await page.evaluate(() => new Promise<void>((done) => {
    const open = indexedDB.open('wobbo')
    open.onsuccess = () => {
      const transaction = open.result.transaction(['values', 'changes'], 'readwrite')
      transaction.objectStore('values').put({ user: { id: 'x' }, projects: null }, 'data')
      const all = transaction.objectStore('changes').getAll()
      transaction.oncomplete = () => {
        const [change] = all.result
        // As if the page closed right after storing it, and one that was only noted.
        localStorage.setItem(change.note, JSON.stringify(change))
        localStorage.setItem('change:1', '{"broken')
        localStorage.setItem('change:2', JSON.stringify({ ...change, id: undefined, note: undefined, body: { ...change.body, id: crypto.randomUUID(), content: 'Noted' } }))
        done()
      }
    }
  }))
  const sent: string[] = []
  page.on('request', (request) => { if (request.method() === 'POST') sent.push(request.postDataJSON()?.content) })
  connection.set('up')
  await page.goto(app.url)
  await app.saved((state) => state.tasks.map((task) => task.content).sort()).toEqual(['Noted', 'Stored'])
  expect(sent.sort()).toEqual(['Noted', 'Stored'])
  expect(await page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('change:')))).toEqual([])
})

test('gets past a change that something in between refuses', async ({ app, connection }) => {
  const { page } = app
  connection.refuse = /Huge/
  await app.quickAdd('Huge', 'Small')
  await expect(page.getByText('The server has a problem.')).toBeVisible({ timeout: 12_000 })
  for (let i = 0; i < 6; i++) await page.evaluate(() => dispatchEvent(new Event('online'))).then(() => page.waitForTimeout(250))
  await page.getByRole('button', { name: 'Skip “Huge”' }).click()
  await app.sure('Skip change')
  await app.savedTask('Small').not.toBeNull()
  await expect(page.getByText(/Couldn't save “Huge”/)).toBeVisible()
})

test('keeps what was being typed when the session ends', async ({ app }) => {
  const { page } = app
  await app.quickAdd('Call mom today')
  await app.savedTask('Call mom').not.toBeNull()
  await app.nameOf('Call mom').click()
  await app.dialog.getByLabel('Comment', { exact: true }).fill('About the party')
  await page.context().clearCookies()
  await page.evaluate(() => dispatchEvent(new Event('online')))
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible({ timeout: 12_000 })
  await app.signIn()
  await app.open('/today', 'Today')
  await app.nameOf('Call mom').click()
  await expect(app.dialog.getByLabel('Comment', { exact: true })).toHaveValue('About the party')
})

test('starts over when a part is gone after an upgrade', async ({ app, connection, browser }) => {
  await app.addTask('Buy milk')
  connection.gone = /assets\/Trash-.*js/
  const other = await newPerson(browser, connection.url, { serviceWorkers: 'block' })
  const { page } = other
  await page.goto(connection.url)
  await other.signIn()
  await page.evaluate(() => ((window as any).old = true))
  await page.getByRole('link', { name: 'Trash' }).click()
  await expect.poll(() => page.evaluate(() => (window as any).old).catch(() => true)).toBeUndefined()
  // Only once, or it would never end.
  await expect(page.getByText('This couldn’t be loaded')).toBeVisible()
  connection.gone = undefined
  await page.reload()
  await expect(page.getByText('The trash is empty')).toBeVisible()
  await page.context().close()
})

test('keeps the parts of the version before, which may still be open', async ({ app, connection }) => {
  const { page } = app
  await isStored(app)
  const paths = () => page.evaluate(async () => (await (await caches.open('app')).keys()).map(({ url }) => new URL(url).pathname))
  const trash = (await paths()).find((path) => /Trash-.*js/.test(path))!
  expect(trash).toBeTruthy()
  const upgrade = async (version: number) => {
    connection.html = (html) => html.replace(/<link[^>]*Trash-[^>]*js">/, '').replace('</head>', `<link rel="part" href="/assets/${version}.js"></head>`)
    const tab = await page.context().newPage()
    await tab.goto(connection.url)
    await expect.poll(async () => (await paths()).includes(`/assets/${version}.js`)).toBe(true)
    await tab.waitForTimeout(500)
    await tab.close()
  }
  await upgrade(1)
  expect(await paths()).toContain(trash)
  connection.gone = /assets\/Trash-.*js/
  await page.getByRole('link', { name: 'Trash' }).click()
  await expect(page.getByText('The trash is empty')).toBeVisible()
  await upgrade(2)
  expect(await paths()).not.toContain(trash)
  expect(await paths()).toContain('/assets/1.js')
})

test('opens parts that were never used without a connection', async ({ app, connection }) => {
  const { page } = app
  await isStored(app)
  connection.set('dead')
  await isOffline(app)
  await page.goto(app.url + '/statistics').catch(() => {})
  await expect(page.getByRole('heading', { name: 'Statistics', level: 1 })).toBeVisible()
  await page.keyboard.press('?')
  await expect(app.dialog).toBeVisible()
})

test('sends a long queue exactly once, also when closed halfway', async ({ app, connection }) => {
  test.setTimeout(90_000)
  const { page } = app
  await isStored(app)
  connection.set('dead')
  await isOffline(app)
  await page.keyboard.press('q')
  const description = app.dialog.getByLabel('Description')
  await description.fill(Array.from({ length: 200 }, (_, i) => `Item number ${i}`).join('\n'))
  await description.press('ControlOrMeta+a')
  await description.press('ControlOrMeta+x')
  await app.dialog.getByLabel('Task name').press('ControlOrMeta+v')
  await app.dialog.getByRole('button', { name: 'Add 200 tasks' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByText('200 changes are saved')).toBeVisible()
  connection.set('up')
  await page.evaluate(() => dispatchEvent(new Event('online')))
  await app.saved((state) => state.tasks.length > 20).toBe(true)
  await page.reload()
  await expect.poll(async () => (await app.state()).tasks.length, { timeout: 40_000 }).toBe(200)
  expect(new Set((await app.state()).tasks.map(({ content }) => content)).size).toBe(200)
})

test('is offline when a login page of the network answers everything', async ({ app, connection }) => {
  const { page } = app
  connection.set('portal')
  await isOffline(app)
  await app.quickAdd('Written on a train')
  await expect(page.getByText('1 change is saved')).toBeVisible()
  connection.set('up')
  await isOnline(app)
  await app.savedTask('Written on a train').not.toBeNull()
})

const wake = (page: Page) => page.evaluate(() => dispatchEvent(new Event('online')))
/** The names of what is stored. */
const storedValues = (page: Page) => page.evaluate(() => new Promise<string[]>((done) => {
  const open = indexedDB.open('wobbo')
  open.onsuccess = () => {
    const keys = open.result.transaction('values').objectStore('values').getAllKeys()
    keys.onsuccess = () => done(keys.result.map(String))
  }
}))

test('gets over a problem of the server in every tab', async ({ app, connection }) => {
  const { page } = app
  connection.set('failing')
  await app.quickAdd('Buy bread')
  const tab = await page.context().newPage()
  await tab.goto(app.url)
  for (const each of [page, tab]) await expect(each.getByText('The server has a problem.')).toBeVisible({ timeout: 15_000 })
  connection.set('up')
  await wake(page)
  await app.savedTask('Buy bread').not.toBeNull()
  for (const each of [page, tab]) await expect(each.getByText('The server has a problem.')).toHaveCount(0, { timeout: 15_000 })
})

test('keeps new tasks in their project when only the section or task they were in is gone', async ({ app, connection, server, browser }) => {
  const { page } = app
  const project = await app.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
  const section = await app.api('POST', `/projects/${project.id}/sections`, { name: 'Beds' })
  const parent = await app.addTask('Prune roses', { project_id: project.id })
  await app.open('/project/' + project.id, 'Garden')
  await expect(page.getByText('Beds')).toBeVisible()
  await expect(app.row('Prune roses')).toBeVisible()
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Plant tulips /Beds')
  await app.nameOf('Prune roses').click()
  await app.dialog.getByRole('button', { name: 'Add subtask' }).click()
  await page.keyboard.type('Find the shears')
  await page.keyboard.press('Enter')
  await expect(page.getByText('2 changes are saved')).toBeVisible()
  const other = await newPerson(browser, server.url)
  await other.page.goto(server.url)
  await other.signIn()
  await other.api('DELETE', '/sections/' + section.id)
  await other.api('DELETE', '/tasks/' + parent.id)
  connection.set('up')
  await wake(page)
  await app.savedTask('Find the shears').toMatchObject({ project_id: project.id, parent_id: null })
  expect(await app.task('Plant tulips')).toMatchObject({ project_id: project.id, section_id: null })
  await other.page.context().close()
})

test('keeps the page open when a part can not be loaded because the connection is gone', async ({ app, connection, browser }) => {
  await app.addTask('Buy milk')
  const other = await newPerson(browser, connection.url, { serviceWorkers: 'block' })
  const { page } = other
  await page.goto(connection.url)
  await other.signIn()
  // Without anything noticing yet.
  connection.mode = 'dead'
  await page.getByRole('link', { name: 'Trash' }).click()
  await expect(page.getByText('This couldn’t be loaded')).toBeVisible()
  await page.getByRole('link', { name: 'Inbox' }).click()
  await expect(other.row('Buy milk')).toBeVisible()
  await page.context().close()
})

test('loads everything over a slow connection', async ({ app, connection }) => {
  test.setTimeout(90_000)
  const { page } = app
  connection.slow = { path: /state/, ms: 24_000 }
  await app.addTask('From elsewhere')
  await wake(page)
  await page.getByRole('link', { name: 'Inbox' }).click()
  // Another load may have started just before.
  await expect(app.row('From elsewhere')).toBeVisible({ timeout: 60_000 })
  await expect(page.getByText('Offline.')).toHaveCount(0)
})

test('does not store what every search finds', async ({ app }) => {
  const { page } = app
  await page.getByRole('link', { name: 'Completed' }).click()
  // Searching right away would replace loading the whole list.
  await expect.poll(async () => (await storedValues(page)).some((key) => key.startsWith('/tasks/completed'))).toBe(true)
  const found = page.waitForResponse(/completed\?.*search=milk/)
  await page.getByRole('searchbox').fill('milk')
  await (await found).finished()
  // Storing it would happen right after.
  await page.waitForTimeout(500)
  expect((await storedValues(page)).filter((key) => key.includes('search='))).toEqual([])
})

test('shows changes that were made right before closing', async ({ app, connection, browserName }) => {
  test.skip(browserName === 'webkit', 'Its test version doesn’t reload from a service worker when the server is gone.')
  const { page } = app
  await app.quickAdd('Buy milk today', 'Buy eggs today')
  await app.savedTask('Buy eggs').not.toBeNull()
  await isStored(app)
  connection.set('dead')
  await isOffline(app)
  for (const name of ['Buy milk', 'Buy eggs']) {
    await page.evaluate((name) => {
      document.querySelector<HTMLElement>(`[aria-label^="Complete ${name}"]`)!.click()
      location.reload()
    }, name)
    await expect(page.getByText(/changes? (is|are) saved/)).toBeVisible({ timeout: 12_000 })
    await expect(app.row(name)).toHaveCount(0)
  }
  await expect(page.getByText('2 changes are saved')).toBeVisible()
})

test('says that changes are safe when signing in again is needed, but not whose', async ({ app, connection }) => {
  const { page } = app
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Secret plan')
  await page.context().clearCookies()
  connection.set('up')
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible({ timeout: 12_000 })
  await expect(page.getByText('1 change is saved on this device')).toBeVisible()
  await expect(page.getByText('Secret plan')).toHaveCount(0)
  await app.signIn()
  await app.savedTask('Secret plan').not.toBeNull()
})

test('does not claim that nothing happened when the answer got lost', async ({ app, connection }) => {
  const { page } = app
  await app.open('/settings/account', 'Settings')
  await page.getByLabel('Name', { exact: true }).fill('Annabel')
  connection.mode = 'lossy'
  await page.getByLabel('Name', { exact: true }).press('Enter')
  await expect(page.getByText(/connection was lost. Check whether this worked/)).toBeVisible()
})

test('explains when something in between asks to sign in', async ({ app, connection }) => {
  const { page } = app
  await isStored(app)
  await page.evaluate(() => ((window as any).old = true))
  connection.login = 'http://127.0.0.1:9/login'
  await wake(page)
  await app.quickAdd('Written behind a login')
  await expect(page.getByText(/asks you to sign in/)).toBeVisible({ timeout: 12_000 })
  await expect(page.getByText('1 change is saved')).toBeVisible()
  connection.login = undefined
  await page.getByRole('button', { name: 'Open sign-in page' }).click()
  await expect.poll(() => page.evaluate(() => (window as any).old).catch(() => true)).toBeUndefined()
  await app.savedTask('Written behind a login').not.toBeNull()
})

test('does not mention a connection that is back in a moment', async ({ app, connection }) => {
  const { page } = app
  await page.evaluate(() => {
    new MutationObserver(() => { if (document.querySelector('main [role=status]')?.textContent?.includes('Offline')) (window as any).bothered = true }).observe(document.body, { childList: true, subtree: true })
  })
  connection.set('dead')
  await page.waitForTimeout(800)
  connection.set('up')
  await wake(page)
  await page.waitForTimeout(4000)
  expect(await page.evaluate(() => (window as any).bothered)).toBeUndefined()
})

test('says that it is still sending when that takes long', async ({ app, connection }) => {
  const { page } = app
  connection.slow = { path: /tasks/, ms: 5000 }
  await app.quickAdd('One', 'Two')
  await expect(page.getByText(/Sending. 2 changes are saved/)).toBeVisible()
  await app.saved((state) => state.tasks.length).toBe(2)
  await expect(page.getByText(/Sending/)).toHaveCount(0, { timeout: 12_000 })
})

test('leaves changes alone when someone else signs in, until their maker is back', async ({ app, connection, server, browser }) => {
  const { page } = app
  const invite = await app.api('POST', '/invites', {})
  const ben = await newPerson(browser, server.url)
  await ben.signUp('Ben', 'ben@example.com', '/invite/' + invite.token)
  await ben.page.context().close()
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('Gift for Ben')
  await page.context().clearCookies()
  connection.set('up')
  await expect(page.getByRole('heading', { name: 'Sign in to Wobbo' })).toBeVisible({ timeout: 12_000 })
  await app.signIn('ben@example.com')
  await app.quickAdd('Of Ben')
  await app.saved((state) => state.tasks.map(({ content }) => content)).toEqual(['Of Ben'])
  await expect(page.getByText('Gift for Ben')).toHaveCount(0)
  await page.getByRole('button', { name: /^Ben/ }).first().click()
  await page.getByRole('button', { name: 'Sign out', exact: true }).first().click()
  await app.signIn()
  await app.saved((state) => state.tasks.map(({ content }) => content)).toEqual(['Gift for Ben'])
})

test('moves to the new version after being away, but not while typing', async ({ app, connection }) => {
  const { page } = app
  await isStored(app)
  await page.evaluate(() => ((window as any).old = true))
  connection.html = (html) => html.replace(/(<script type="module"[^>]* src="[^"?]+)"/, '$1?2"')
  const isOld = () => page.evaluate(() => (window as any).old ?? false).catch(() => 'reloading')
  /** Leave the app for some minutes. */
  const leave = (minutes: number) => page.evaluate((minutes) => {
    const now = Date.now
    const set = (hidden: boolean) => {
      Object.defineProperty(document, 'hidden', { value: hidden, configurable: true })
      document.dispatchEvent(new Event('visibilitychange'))
    }
    set(true)
    Date.now = () => now() + minutes * 60_000
    set(false)
    Date.now = now
  }, minutes)
  await leave(5)
  await page.waitForTimeout(1500)
  expect(await isOld()).toBe(true)
  await page.keyboard.press('q')
  await app.dialog.getByLabel('Task name').fill('Half a thought')
  await leave(60)
  await page.waitForTimeout(1500)
  expect(await isOld()).toBe(true)
  await expect(app.dialog.getByLabel('Task name')).toHaveValue('Half a thought')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Escape')
  await app.savedTask('Half a thought').not.toBeNull()
  await leave(60)
  await expect.poll(isOld).toBe(false)
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
  // Not again.
  await page.evaluate(() => ((window as any).old = true))
  await leave(60)
  await page.waitForTimeout(1500)
  expect(await isOld()).toBe(true)
})

test('catches up after others deleted and changed a lot meanwhile', async ({ app, connection, server, browser }) => {
  const { page } = app
  const names = ['One', 'Two', 'Three', 'Four', 'Done']
  const ids: string[] = []
  for (const name of names) ids.push((await app.addTask(name)).id)
  const kept = await app.addTask('Kept')
  await app.open('/inbox', 'Inbox')
  await expect(app.row('Kept')).toBeVisible()
  connection.set('dead')
  await isOffline(app)
  for (const name of ['One', 'Two', 'Three', 'Four', 'Kept']) {
    // Twice, which is only worth one message.
    for (const priority of [1, 2]) {
      await app.nameOf(name).focus()
      await page.keyboard.press(`${priority}`)
    }
  }
  await page.getByLabel('Complete Done').click()
  await expect(page.getByText('11 changes are saved')).toBeVisible()
  const other = await newPerson(browser, server.url)
  await other.page.goto(server.url)
  await other.signIn()
  for (const id of ids) await other.api('DELETE', '/tasks/' + id)
  await other.api('PATCH', '/tasks/' + kept.id, { content: 'Renamed' })
  connection.set('up')
  await wake(page)
  await expect(page.getByText(/Couldn't save “.*it no longer exists/)).toHaveCount(4, { timeout: 15_000 })
  await app.savedTask('Renamed').toMatchObject({ priority: 2 })
  await expect(app.row('Renamed')).toBeVisible()
  await page.getByRole('button', { name: 'Dismiss all 4 messages' }).click()
  await expect(page.getByText(/Couldn't save/)).toHaveCount(0)
  await other.page.context().close()
})

test('sends what several tabs changed without a connection, once and in order', async ({ app, connection }) => {
  const { page } = app
  await app.quickAdd('Shared')
  await app.savedTask('Shared').not.toBeNull()
  await app.open('/inbox', 'Inbox')
  const tab = new App(await page.context().newPage(), app.url)
  await tab.open('/inbox', 'Inbox')
  connection.set('dead')
  await isOffline(app)
  await app.quickAdd('First')
  await expect(tab.row('First')).toBeVisible()
  await tab.quickAdd('Second')
  await expect(app.row('Second')).toBeVisible()
  await tab.page.getByLabel('Complete First').click()
  await expect(app.row('First')).toHaveCount(0)
  await app.quickAdd('Third')
  await expect(tab.row('Third')).toBeVisible()
  const sent: string[] = []
  for (const each of [page, tab.page]) each.on('request', (request) => { if (request.method() === 'POST') sent.push(request.postDataJSON()?.content ?? 'complete') })
  connection.set('up')
  await Promise.all([wake(page), wake(tab.page)])
  await app.saved((state) => state.tasks.map(({ content }) => content)).toEqual(['Shared', 'Second', 'Third'])
  expect(sent).toEqual(['First', 'Second', 'complete', 'Third'])
  for (const each of [app, tab]) {
    await isOnline(each)
    await expect(each.page.locator('main [data-task]')).toHaveCount(3)
  }
})

test('a deleted project never takes along what was moved out of it', async ({ app, connection }) => {
  const { page } = app
  const { id } = await app.api('POST', '/projects', { name: 'Garden', color: 'teal', layout: 'list' })
  await app.addTask('Weeds', { project_id: id })
  await app.open(`/project/${id}`, 'Garden')
  // Moving it doesn't arrive for now.
  connection.refuse = /project_id/
  await app.nameOf('Weeds').click({ button: 'right' })
  await page.getByRole('button', { name: 'Move to…' }).click()
  await page.locator('.menu:visible').last().getByRole('button', { name: 'Inbox' }).click()
  await expect(app.row('Weeds')).toHaveCount(0)
  await page.getByRole('button', { name: 'Project actions' }).click()
  await page.getByRole('button', { name: 'Delete', exact: true }).click()
  await app.sure('Delete project')
  // Undoing the move would put it back in there.
  await expect(page.getByText('“Garden” deleted')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Undo' })).toHaveCount(1)
  await page.goto(`${app.url}/healthz`)
  await page.waitForTimeout(1000)
  expect((await app.task('Weeds'))?.project_id).toBe(id)
  connection.refuse = undefined
  await app.open('/inbox', 'Inbox')
  await app.saved((state) => state.projects.some((project) => project.id === id)).toBe(false)
  await app.savedTask('Weeds').not.toBeNull()
})
