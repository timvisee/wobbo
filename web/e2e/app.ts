// Starts a server for each test, and has shortcuts for what most tests do.
import { spawn } from 'node:child_process'
import { mkdir, mkdtemp, rm } from 'node:fs/promises'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test as base, expect, type Browser, type Locator, type Page } from '@playwright/test'
import type { Data as State, Task } from '../src/lib/types'

export { expect }
export const PASSWORD = 'correct horse'
const BINARY = resolve(process.env.WOBBO_BIN ?? '../target/debug/wobbo')

const isFree = (port: number) => new Promise<boolean>((done) => {
  const server = createServer().once('error', () => done(false)).listen(port, '127.0.0.1', () => server.close(() => done(true)))
})
/** Kept with a folder while it's in use, as other tests look for one at the same time. Below those that the system hands out. */
export async function takePort() {
  for (;;) {
    const port = 20_000 + Math.floor(Math.random() * 12_000)
    const taken = join(tmpdir(), `wobbo-port-${port}`)
    if (!(await mkdir(taken).then(() => true, () => false))) continue
    const release = () => rm(taken, { recursive: true, force: true })
    if (await isFree(port)) return { port, release }
    await release()
  }
}

/** Starts a server with an empty database. Returns its address, and how to stop it. */
export async function startServer(env: Record<string, string> = {}, port?: number) {
  let release = async () => {}
  if (port === undefined) ({ port, release } = await takePort())
  const dir = await mkdtemp(join(tmpdir(), 'wobbo-'))
  // On localhost browsers allow everything that otherwise needs HTTPS.
  const url = `http://localhost:${port}`
  const process = spawn(BINARY, { env: { RUST_LOG: 'warn', WOBBO_LISTEN: `127.0.0.1:${port}`, WOBBO_PUBLIC_URL: url, WOBBO_DATABASE_URL: `sqlite://${dir}/t.db?mode=rwc`, ...env } })
  let log = ''
  process.stderr.on('data', (data) => (log += data))
  process.stdout.on('data', (data) => (log += data))
  const exited = new Promise((done) => process.once('exit', done))
  for (let i = 0; ; i++) {
    if (await fetch(url + '/healthz').then((response) => response.ok, () => false)) break
    if (i > 100 || process.exitCode !== null) throw new Error('The server did not start: ' + log)
    await new Promise((done) => setTimeout(done, 50))
  }
  return { url, port, log: () => log, stop: async () => { process.kill(); await exited; await rm(dir, { recursive: true, force: true }); await release() } }
}

export class App {
  constructor(readonly page: Page, readonly url: string) {}

  /** Calls the API as the person who is signed in on this page. */
  api<T = any>(method: string, path: string, body?: unknown): Promise<T> {
    return this.page.evaluate(async ([method, path, body]) => {
      const response = await fetch('/api' + path, { method: method as string, headers: body ? { 'content-type': 'application/json' } : {}, body: body ? JSON.stringify(body) : undefined })
      if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`)
      return response.status === 204 ? null : response.json()
    }, [method, path, body] as const)
  }

  state = () => this.api<State & { user: any }>('GET', '/state')
  task = async (content: string): Promise<Task | undefined> => (await this.state()).tasks.find((task) => task.content === content)
  addTask = (content: string, details: Record<string, unknown> = {}) => this.api<{ id: string }>('POST', '/tasks', { content, ...details })

  /** Waits until the server knows about this. */
  saved = (get: (state: State & { user: any }) => unknown) => expect.poll(async () => get(await this.state()))
  savedTask = (content: string) => expect.poll(async () => (await this.task(content)) ?? null)

  async signUp(name = 'Anna', email = 'anna@example.com', path = '/') {
    await this.page.goto(this.url + path)
    await this.page.getByLabel('Name').fill(name)
    await this.page.getByLabel('Email').fill(email)
    await this.page.getByLabel('Password').fill(PASSWORD)
    await this.page.getByRole('button', { name: /^Create (administrator )?account$/ }).click()
    // The first one sets up the server.
    if (path === '/') {
      await expect(this.page.getByRole('heading', { name: /^(Today|Set up your server)/, level: 1 })).toBeVisible()
      if (this.page.url().endsWith('/setup')) await this.page.getByRole('link', { name: 'Go to my tasks' }).click()
    }
    // An invite for a project opens that instead.
    if (path === '/') await expect(this.page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible()
    else await expect(this.page.getByLabel('Password')).toHaveCount(0)
  }

  async signIn(email = 'anna@example.com', password = PASSWORD) {
    await this.page.getByLabel('Email').fill(email)
    await this.page.getByLabel('Password').fill(password)
    await this.page.getByRole('button', { name: 'Sign in' }).click()
    await expect(this.page.getByLabel('Password')).toHaveCount(0)
  }

  async open(path: string, heading: string | RegExp) {
    await this.page.goto(this.url + path)
    await expect(this.page.getByRole('heading', { name: heading, level: 1 })).toBeVisible()
  }

  /** Goes on with what the app asks about first. */
  sure = (button: string) => this.dialog.last().getByRole('button', { name: button, exact: true }).click()
  get dialog() { return this.page.locator('dialog[open]') }
  /** Wait until a dialog is closed, also for the page, which hears about it a moment later. */
  async closed() {
    await expect(this.dialog).toHaveCount(0)
    await this.page.evaluate(() => new Promise<void>((done) => setTimeout(() => requestAnimationFrame(() => done()), 30)))
  }
  row = (text: string) => this.page.locator('main [data-task]').filter({ hasText: text })
  nameOf = (text: string) => this.row(text).locator('[data-open]').first()
  async undo() {
    // Right after a dialog closes, only messages from before it are there.
    await this.page.waitForTimeout(150)
    await this.page.getByRole('button', { name: 'Undo' }).last().click()
  }

  async quickAdd(...texts: string[]) {
    await this.page.keyboard.press('q')
    const field = this.dialog.getByLabel('Task name')
    for (const text of texts) {
      await field.fill(text)
      await field.press('Enter')
      await expect(field).toHaveValue('')
    }
    await this.page.keyboard.press('Escape')
    await expect(this.dialog).toHaveCount(0)
  }

  /** Drags like a person does. The list only moves along every now and then. */
  async drag(from: Locator, to: Locator, at: { x: number; y: number }, during?: () => Promise<void>) {
    const { mouse } = this.page
    const a = (await from.boundingBox())!, b = (await to.boundingBox())!
    const start = { x: a.x + 12, y: a.y + 9 }, end = { x: b.x + at.x, y: b.y + at.y }
    await mouse.move(start.x, start.y)
    await mouse.down()
    for (let i = 1; i <= 16; i++) {
      await mouse.move(start.x + ((end.x - start.x) * i) / 16, start.y + ((end.y - start.y) * i) / 16)
      await this.page.waitForTimeout(35)
    }
    await this.page.waitForTimeout(450)
    await during?.()
    await mouse.up()
    await this.page.waitForTimeout(300)
  }
}

export async function newPerson(browser: Browser, url: string, options = {}) {
  const context = await browser.newContext(options)
  const page = await context.newPage()
  return new App(page, url)
}

/** `app` is a page where Anna just signed up. `fresh` is one without an account. */
export const test = base.extend<{ server: Awaited<ReturnType<typeof startServer>>; fresh: App; app: App }>({
  server: async ({}, use) => {
    const server = await startServer()
    await use(server)
    await server.stop()
    expect(server.log().split('\n').filter((line) => /ERROR|panicked/.test(line)), 'server errors').toEqual([])
  },
  fresh: async ({ page, server }, use) => {
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    await use(new App(page, server.url))
    expect(errors, 'errors in the page').toEqual([])
  },
  app: async ({ fresh }, use) => {
    await fresh.signUp()
    await use(fresh)
  },
})

/** The day some days from now, as the page sees it. */
export const day = (app: App, days: number) => app.page.evaluate((days) => { const date = new Date(); date.setDate(date.getDate() + days); return date.toLocaleDateString('sv') }, days)

/** Bob joins a project of Anna. */
export async function joinProject(app: App, browser: Browser, project: string) {
  const { token } = await app.api('POST', `/projects/${project}/invites`)
  const bob = await newPerson(browser, app.url)
  await bob.page.goto(`${app.url}/invite/${token}`)
  await bob.page.getByLabel('Name').fill('Bob')
  await bob.page.getByLabel('Email').fill('bob@example.com')
  await bob.page.getByLabel('Password').fill(PASSWORD)
  await bob.page.getByRole('button', { name: 'Create account' }).click()
  await expect(bob.page.getByLabel('Password')).toHaveCount(0)
  return bob
}
