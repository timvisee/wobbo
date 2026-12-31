// Takes the screenshots for the documentation, of a server with the examples of
// `wobbo demo`. Run it with `npm run screenshots`, after building the app and
// the server. It also writes docs/screenshots.md, so change captions here.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { startServer } from '../e2e/app'

const DOCS = resolve('../docs')
const PASSWORD = 'plenty of examples'

interface Shot {
  file: string
  title: string
  text: string
  path: string
  /** What to do before taking the picture. */
  prepare?: (page: Page) => Promise<unknown>
  dark?: boolean
  /** Also take a dark one, as the README follows the theme of the reader. */
  both?: boolean
  phone?: boolean
  /** Without an account. */
  visitor?: boolean
}

const task = (page: Page, name: string) => page.locator('main').getByText(name, { exact: true }).first().click()
/** Opens a project from the sidebar. */
const project = (name: string) => async (page: Page) => {
  await page.locator('aside').getByRole('link', { name }).first().click()
  await expect(page.getByRole('heading', { name, level: 1 })).toBeVisible()
}

const SHOTS: Record<string, Shot[]> = {
  'Every day': [
    { file: 'today', both: true, title: 'Today', text: 'What is overdue, what is for today, and chores that it is a good time for.', path: '/today' },
    { file: 'upcoming', title: 'Upcoming', text: 'The days ahead.', path: '/upcoming' },
    { file: 'plan', both: true, title: 'Plan my day', text: 'Go through your tasks one at a time.', path: '/plan' },
    { file: 'quick-add', title: 'Quick add', text: 'Dates, priorities, labels and projects are recognized while typing.', path: '/today', prepare: async (page) => {
      await page.keyboard.press('q')
      await page.keyboard.type('Water the plants every monday 9:00 p2 @quick ')
    } },
    { file: 'search', title: 'Search', text: 'Finds tasks, projects, templates, settings and things to do.', path: '/today', prepare: async (page) => {
      await page.keyboard.press('/')
      await page.keyboard.type('pla')
    } },
  ],
  Projects: [
    { file: 'board', title: 'Board', text: 'Sections as columns, to drag tasks between.', path: '/today', prepare: project('Trip to Norway') },
    { file: 'list', both: true, title: 'List', text: 'The same as a list, with a header that everyone in the project sees.', path: '/today', prepare: project('Home') },
    { file: 'task', title: 'A task', text: 'With a description, subtasks, comments and activity.', path: '/today', prepare: async (page) => {
      await project('Home')(page)
      await task(page, 'Compare home insurance')
    } },
    { file: 'waiting', title: 'Waiting', text: 'Tasks that wait for a day, or for another task.', path: '/waiting' },
    { file: 'share', title: 'Sharing', text: 'Invite people, or create a link for guests without an account.', path: '/today', prepare: async (page) => {
      await project('Groceries')(page)
      await page.getByRole('button', { name: 'Share', exact: true }).click()
    } },
  ],
  'For others': [
    { file: 'guest', title: 'Guest link', text: 'A shopping list that works without an account.', path: 'guest', visitor: true },
    { file: 'wall', both: true, title: 'Wall display', text: 'Who does what today, for a screen in the kitchen.', path: 'wall', visitor: true },
  ],
  Insight: [
    { file: 'statistics', title: 'Statistics', text: 'What you completed, with a daily goal and a streak.', path: '/statistics' },
    { file: 'activity', title: 'Activity', text: 'Who did what, for all of your projects.', path: '/activity' },
  ],
  'Settings and administration': [
    { file: 'settings', title: 'Settings', text: 'Theme, color, start page and more.', path: '/settings' },
    { file: 'appearance', title: 'Appearance', text: 'Your own colors and font, next to a preview.', path: '/settings', prepare: (page) => page.getByRole('button', { name: /advanced|customi[sz]e/i }).first().click() },
    { file: 'templates', title: 'Templates', text: 'Lists to use again, with dates that move along.', path: '/settings/templates' },
    { file: 'api', title: 'API keys and webhooks', text: 'For scripts and other apps.', path: '/settings/api' },
    { file: 'admin', title: 'Administration', text: 'How the server is doing.', path: '/admin' },
    { file: 'audit-log', title: 'Audit log', text: 'Who signed in, and what was shared.', path: '/admin/log' },
  ],
  'Dark, and on a phone': [
    { file: 'dark', title: 'Dark', text: 'Follows your device, or what you choose.', path: '/today', prepare: project('Trip to Norway'), dark: true },
    { file: 'sign-in', title: 'Signing in', text: 'The landscape follows the time of day and the season.', path: '/', visitor: true },
    { file: 'phone-today', title: 'Today on a phone', text: 'With the most used pages at the bottom.', path: '/today', phone: true },
    { file: 'phone-task', title: 'A task on a phone', text: 'This one waits for another task.', path: '/waiting', phone: true, dark: true, prepare: (page) => task(page, 'Feed the plants') },
  ],
}

let server: Awaited<ReturnType<typeof startServer>>
let dir: string
let cookies: Awaited<ReturnType<BrowserContext['cookies']>>

test.beforeAll(async ({ browser }) => {
  dir = mkdtempSync(join(tmpdir(), 'wobbo-docs-'))
  const env = { WOBBO_DATABASE_URL: `sqlite://${dir}/demo.db?mode=rwc` }
  execFileSync(resolve(process.env.WOBBO_BIN ?? '../target/debug/wobbo'), ['demo', PASSWORD], { cwd: dir, env: { ...process.env, ...env } })
  server = await startServer(env)
  const context = await browser.newContext()
  const login = await context.request.post(server.url + '/api/auth/login', { data: { email: 'robin@example.com', password: PASSWORD } })
  expect(login.ok()).toBe(true)
  cookies = await context.cookies()
  await context.close()
})
test.afterAll(async () => {
  await server.stop()
  rmSync(dir, { recursive: true })
})

/** The private links of the examples, which differ each time. */
async function linkTo(page: Page, kind: string): Promise<string> {
  const get = async (path: string) => (await page.request.get(server.url + '/api' + path)).json()
  if (kind === 'wall') return `/wall/${(await get('/me/walls'))[0].token}`
  const { projects } = await get('/state')
  const { id } = projects.find(({ name }: { name: string }) => name === 'Groceries')
  return `/shared/${(await get(`/projects/${id}/links`))[0].token}`
}

const ALL = Object.values(SHOTS).flat().flatMap((shot) => (shot.both ? [shot, { ...shot, file: `${shot.file}-dark`, dark: true }] : [shot]))
for (const shot of ALL) {
  test(shot.file, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: shot.dark ? 'dark' : 'light' })
    if (shot.phone) await page.setViewportSize({ width: 390, height: 844 })
    let { path } = shot
    await context.addCookies(cookies)
    if (!path.startsWith('/')) path = await linkTo(page, path)
    if (shot.visitor) await context.clearCookies()
    // Always in the morning, or greetings and the sky depend on when this runs.
    // The wall display turns dark at 20:00 in the timezone of the account, whatever the browser prefers.
    await page.clock.setSystemTime(new Date().setHours(shot.dark && shot.path === 'wall' ? 21 : 9, 41, 0, 0))
    await page.goto(server.url + path)
    await expect(page.locator('h1, [role=main], main').first()).toBeVisible()
    await page.waitForLoadState('networkidle').catch(() => {})
    await shot.prepare?.(page)
    await expect(page.getByRole('progressbar', { name: 'Loading' })).toHaveCount(0)
    await page.evaluate(() => document.fonts.ready)
    // Nothing should look like the mouse is on it.
    await page.mouse.move(0, 0)
    await page.waitForTimeout(400)
    await page.screenshot({ path: `${DOCS}/images/${shot.file}.png`, animations: 'disabled', caret: 'hide' })
  })
}

test('page with all of them', () => {
  const sections = Object.entries(SHOTS).map(([title, shots]) =>
    [`## ${title}`, ...shots.map(({ file, title, text, phone }) => {
      const image = phone ? `<img src="images/${file}.png" alt="${title}" width="300">` : `![${title}](images/${file}.png)`
      return `### ${title}\n\n${text}\n\n${image}`
    })].join('\n\n'))
  writeFileSync(`${DOCS}/screenshots.md`, `<!-- Written by web/screenshots/docs.spec.ts, change it there. -->\n\n# Screenshots\n\nThese show the examples of \`wobbo demo\`. See [Development](development.md#screenshots) for how to take them again.\n\n${sections.join('\n\n')}\n`)
})
