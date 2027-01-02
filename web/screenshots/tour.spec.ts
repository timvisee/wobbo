// Takes the pictures of the website for the tour, see tour.mjs and docs/development.md.
// Run it with `npm run tour:computer`, and `-- -g today` for just that one.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { startServer } from '../e2e/app'
import { startTodoist } from './tour-todoist'
import { save } from './tour-pictures.mjs'
import { PASSWORD, ROOMS } from './tour.mjs'

let server: Awaited<ReturnType<typeof startServer>>
let dir: string
let todoist: Awaited<ReturnType<typeof startTodoist>>
let cookies: Awaited<ReturnType<BrowserContext['cookies']>>

test.beforeAll(async ({ browser }) => {
  dir = mkdtempSync(join(tmpdir(), 'wobbo-tour-'))
  todoist = await startTodoist()
  const env = { WOBBO_DATABASE_URL: `sqlite://${dir}/demo.db?mode=rwc`, WOBBO_SYNC_API: todoist.url }
  execFileSync(resolve(process.env.WOBBO_BIN ?? '../target/debug/wobbo'), ['demo', PASSWORD], { cwd: dir, env: { ...process.env, ...env } })
  server = await startServer(env)
  const context = await browser.newContext()
  expect((await context.request.post(server.url + '/api/auth/login', { data: { email: 'robin@example.com', password: PASSWORD } })).ok()).toBe(true)
  cookies = await context.cookies()
  await context.close()
})
test.afterAll(async () => {
  await server.stop()
  todoist.stop()
  rmSync(dir, { recursive: true })
})

async function pathOf(page: Page, to: string): Promise<string> {
  const get = async (path: string) => (await page.request.get(server.url + '/api' + path)).json()
  if (to === 'wall') return `/wall/${(await get('/me/walls'))[0].token}`
  if (to.startsWith('/')) return to
  const { projects } = await get('/state')
  const id = (name: string) => projects.find((project: { name: string }) => project.name === name).id
  if (to === 'guest') return `/shared/${(await get(`/projects/${id('Groceries')}/links`))[0].token}`
  return `/project/${id(to.split(':')[1])}`
}

/** Begins with syncing, if it doesn't yet. */
async function sync(page: Page) {
  const section = page.getByRole('region', { name: 'Keep in sync' })
  const begin = section.getByRole('button', { name: 'Sync Todoist…' })
  await expect(begin.or(section.getByRole('button', { name: 'Sync now' }))).toBeVisible()
  if (await begin.isVisible()) {
    await begin.click()
    await page.getByLabel('Paste it here:').fill('secret-token')
    await page.getByRole('button', { name: 'Continue' }).click()
    await page.getByRole('button', { name: 'Start syncing' }).click()
  }
  await expect(section.getByText('In sync', { exact: false }).nth(1)).toBeVisible()
}

for (const { id, wide, computer: way } of ROOMS.flatMap((room) => room.stops)) {
  if (!way) continue
  test.describe(() => {
    // Small ones are of a smaller window, to keep them readable.
    test.use(wide ? { deviceScaleFactor: 1.5 } : { viewport: { width: 960, height: 600 }, deviceScaleFactor: 2 })
    for (const dark of [false, true]) {
      test(`${id}${dark ? ' dark' : ''}`, async ({ page, context }) => {
        await context.addCookies(cookies)
        const path = await pathOf(page, way.page!)
        const isVisitor = ['wall', 'guest'].includes(way.page!)
        if (isVisitor) await context.clearCookies()
        await page.emulateMedia({ colorScheme: dark ? 'dark' : 'light' })
        // The wall display turns dark in the evening, whatever the browser prefers.
        await page.clock.setSystemTime(new Date().setHours(dark && way.page === 'wall' ? 21 : 9, 41, 0, 0))
        await page.goto(server.url + path)
        await expect(page.locator('h1, [role=main], main').first()).toBeVisible()
        await page.waitForLoadState('networkidle').catch(() => {})
        if (way.syncing) {
          await sync(page)
          await page.reload()
          await page.waitForLoadState('networkidle')
        }
        for (const to of way.tap ?? []) {
          if (typeof to === 'object') await page.getByLabel(to.fill).fill(to.text)
          else await page.getByRole('button', { name: to, exact: true }).or(page.locator('main').getByText(to, { exact: true })).first().click()
        }
        if (way.scroll) await page.getByRole('heading', { name: way.scroll, exact: true }).first().evaluate((heading) => heading.scrollIntoView({ block: 'start' }))
        if (way.type) {
          await page.keyboard.press(id === 'search' ? '/' : 'q')
          await page.keyboard.type(way.type)
        }
        await expect(page.getByRole('progressbar', { name: 'Loading' })).toHaveCount(0)
        await page.evaluate(() => document.fonts.ready)
        await page.mouse.move(0, 0)
        await page.waitForTimeout(500)
        const png = await page.screenshot({ animations: 'disabled', caret: 'hide' })
        const blank = await context.newPage()
        await save(blank, png, 'computer', id, dark)
      })
    }
  })
}
