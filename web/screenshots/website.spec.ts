// Takes the pictures for website/, sharper than those in docs/ and as WebP. Run it
// with `npm run website:pictures`, after building the app and the server.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { startServer } from '../e2e/app'

const ASSETS = resolve('../website/assets')
const PASSWORD = 'plenty of examples'

interface Shot {
  file: string
  path: string
  phone?: boolean
  visitor?: boolean
  prepare?: (page: Page) => Promise<unknown>
}
const SHOTS: Shot[] = [
  { file: 'board', path: '/today', prepare: async (page) => {
    await page.locator('aside').getByRole('link', { name: 'Trip to Norway' }).first().click()
    await expect(page.getByRole('heading', { name: 'Trip to Norway', level: 1 })).toBeVisible()
  } },
  { file: 'plan', path: '/plan' },
  { file: 'wall', path: 'wall', visitor: true },
  { file: 'phone-today', path: '/today', phone: true },
  { file: 'phone-groceries', path: 'guest', phone: true, visitor: true },
]

test('pictures for the website', async ({ browser }) => {
  const dir = mkdtempSync(join(tmpdir(), 'wobbo-website-'))
  const env = { WOBBO_DATABASE_URL: `sqlite://${dir}/demo.db?mode=rwc` }
  execFileSync(resolve(process.env.WOBBO_BIN ?? '../target/debug/wobbo'), ['demo', PASSWORD], { cwd: dir, env: { ...process.env, ...env } })
  const server = await startServer(env)
  try {
    const login = await browser.newContext()
    expect((await login.request.post(server.url + '/api/auth/login', { data: { email: 'robin@example.com', password: PASSWORD } })).ok()).toBe(true)
    const cookies = await login.cookies()
    const get = async (path: string) => (await login.request.get(server.url + '/api' + path)).json()
    // The private links, which differ each time.
    const { projects } = await get('/state')
    const { id } = projects.find(({ name }: { name: string }) => name === 'Groceries')
    const links: Record<string, string> = { wall: `/wall/${(await get('/me/walls'))[0].token}`, guest: `/shared/${(await get(`/projects/${id}/links`))[0].token}` }

    await Promise.all(SHOTS.flatMap((shot) => [false, true].map(async (dark) => {
      const context = await browser.newContext({
        viewport: shot.phone ? { width: 390, height: 844 } : { width: 1280, height: 800 },
        deviceScaleFactor: 2, colorScheme: dark ? 'dark' : 'light', locale: 'en-US', reducedMotion: 'reduce',
      })
      if (!shot.visitor) await context.addCookies(cookies)
      const page = await context.newPage()
      // The wall display turns dark in the evening, whatever the browser prefers.
      await page.clock.setSystemTime(new Date().setHours(dark && shot.path === 'wall' ? 21 : 9, 41, 0, 0))
      await page.goto(server.url + (links[shot.path] ?? shot.path))
      await expect(page.locator('h1, [role=main], main').first()).toBeVisible()
      await page.waitForLoadState('networkidle').catch(() => {})
      await shot.prepare?.(page)
      await expect(page.getByRole('progressbar', { name: 'Loading' })).toHaveCount(0)
      await page.evaluate(() => document.fonts.ready)
      await page.mouse.move(0, 0)
      await page.waitForTimeout(400)
      const png = await page.screenshot({ animations: 'disabled', caret: 'hide' })
      await context.close()

      const blank = await login.newPage()
      const webp = await blank.evaluate(async (data) => {
        const image = new Image()
        image.src = `data:image/png;base64,${data}`
        await image.decode()
        const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height })
        canvas.getContext('2d')!.drawImage(image, 0, 0)
        return canvas.toDataURL('image/webp', 0.86).split(',')[1]
      }, png.toString('base64'))
      await blank.close()
      writeFileSync(`${ASSETS}/${shot.file}${dark ? '-dark' : ''}.webp`, Buffer.from(webp, 'base64'))
    })))
  } finally {
    await server.stop()
    rmSync(dir, { recursive: true })
  }
})
