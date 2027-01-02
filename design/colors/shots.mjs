// Takes pictures of the app and of the start page in every color. Needs the browser of web/, and a server that was built:
// WOBBO_BIN=../../target/debug/wobbo node shots.mjs [app|site] [color...]
import { execFileSync, spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { MIX, PALETTES, SHOWN, swaps, toLch } from './palettes.mjs'
const { chromium } = createRequire(resolve(process.env.WOBBO_WEB ?? '../../web') + '/')('@playwright/test')
const out = fileURLToPath(new URL('./out/', import.meta.url)), [what = 'all', ...only] = process.argv.slice(2)
const ids = [...SHOWN, 'mix'].filter((id) => !only.length || only.includes(id))
const browser = await chromium.launch()
const blank = await browser.newPage()
async function save(png, file, width) {
  const webp = await blank.evaluate(async ([data, width]) => {
    const image = new Image()
    image.src = `data:image/png;base64,${data}`
    await image.decode()
    const canvas = Object.assign(document.createElement('canvas'), { width, height: Math.round((image.height * width) / image.width) }), pen = canvas.getContext('2d')
    pen.imageSmoothingQuality = 'high'
    pen.drawImage(image, 0, 0, canvas.width, canvas.height)
    return canvas.toDataURL('image/webp', 0.84).split(',')[1]
  }, [png.toString('base64'), width])
  writeFileSync(file, Buffer.from(webp, 'base64'))
}
/** The accent of the app, and Wobbo wherever he is drawn. */
function skin(id, dark) {
  const p = PALETTES[id] ?? MIX, map = PALETTES[id] ? swaps(id) : {}, accent = p.accent[+dark], [, c, h] = toLch(accent)
  const own = id === 'coral' ? '' : `:root { --hue: ${p.hue ?? h.toFixed(0)} !important; --tint: ${p.fill || p.hue ? (dark ? 1.5 : 1.7) : 1} !important; --accent: ${accent} !important; --today: ${accent} !important; --on-accent: ${dark ? '#14161a' : '#fff'} !important; }`
  return own + ['#ff7e67', '#ec6250', '#f4543f', '#3a1420'].filter((hex) => map[hex]).map((hex) => `svg [fill="${hex}" i] { fill: ${map[hex]} } svg [stroke="${hex}" i] { stroke: ${map[hex]} }`).join('')
}
if (what !== 'site') {
  const dir = mkdtempSync(join(tmpdir(), 'wobbo-colors-')), port = 21000 + Math.floor(Math.random() * 9000), url = `http://localhost:${port}`, password = 'plenty of examples'
  const bin = resolve(process.env.WOBBO_BIN ?? '../../target/debug/wobbo'), env = { ...process.env, RUST_LOG: 'warn', WOBBO_DATABASE_URL: `sqlite://${dir}/demo.db?mode=rwc`, WOBBO_LISTEN: `127.0.0.1:${port}`, WOBBO_PUBLIC_URL: url }
  execFileSync(bin, ['demo', password], { cwd: dir, env })
  const server = spawn(bin, { cwd: dir, env, stdio: 'ignore' })
  try {
    while (!(await fetch(url + '/healthz').then((r) => r.ok, () => false))) await new Promise((done) => setTimeout(done, 100))
    const login = await browser.newContext()
    await login.request.post(url + '/api/auth/login', { data: { email: 'robin@example.com', password } })
    const cookies = await login.cookies(), wall = (await (await login.request.get(url + '/api/me/walls')).json())[0].token
    const SHOTS = [['today', '/today'], ['board', '/today', 'Trip to Norway'], ['plan', '/plan'], ['wall', `/wall/${wall}`], ['stats', '/statistics'], ['phone', '/today', null, true]]
    // A few at a time.
    const queue = [...ids]
    await Promise.all([0, 1].map(async () => { for (let id; (id = queue.shift()); ) {
      mkdirSync(`${out}${id}/shots`, { recursive: true })
      // The accents that people can choose already, as they are.
      const choices = id === 'mix' ? ['blue', 'violet', 'rose', 'amber', 'slate'].map((name) => [`plan-${name}`, '/plan', null, false, name]) : []
      await Promise.all([...SHOTS, ...choices].flatMap(([name, path, project, phone, choice]) => [false, true].map(async (dark) => {
        const context = await browser.newContext({ viewport: phone ? { width: 390, height: 867 } : { width: 1280, height: 800 }, deviceScaleFactor: 2, isMobile: !!phone, hasTouch: !!phone, colorScheme: dark ? 'dark' : 'light', locale: 'en-US', reducedMotion: 'reduce', bypassCSP: true })
        if (name !== 'wall') await context.addCookies(cookies)
        const page = await context.newPage()
        await page.clock.setSystemTime(new Date().setHours(dark && name === 'wall' ? 21 : 9, 41, 0, 0))
        await page.goto(url + path)
        await page.locator('h1, [role=main], main').first().waitFor()
        await page.waitForLoadState('networkidle').catch(() => {})
        if (project) { await page.locator('aside').getByRole('link', { name: project }).first().click(); await page.getByRole('heading', { name: project, level: 1 }).waitFor() }
        if (choice) await page.evaluate((name) => { document.documentElement.dataset.accent = name }, choice)
        else await page.addStyleTag({ content: skin(id, dark) || '/**/' })
        await page.evaluate(() => document.fonts.ready)
        // What is filled gets Wobbo's own color with dark text. Only text needs a darker shade.
        if (PALETTES[id]?.fill && !dark) await page.evaluate(([accent, skin, ink]) => {
          const probe = document.body.appendChild(document.createElement('i')), as = (color) => { probe.style.color = color; return getComputedStyle(probe).color }
          const from = as(accent), to = as(skin), dark = as(ink)
          for (const part of document.querySelectorAll('body *')) {
            const { backgroundColor, fill } = getComputedStyle(part)
            if (backgroundColor === from) part.style.setProperty('background-color', to, 'important'), part.style.setProperty('color', dark, 'important')
            if (part instanceof SVGRectElement && fill === from) part.style.setProperty('fill', to, 'important')
          }
          probe.remove()
        }, [PALETTES[id].accent[0], PALETTES[id].skin, PALETTES[id].ink])
        await page.mouse.move(0, 0)
        await page.waitForTimeout(500)
        await save(await page.screenshot({ animations: 'disabled', caret: 'hide' }), `${out}${id}/shots/${name}${dark ? '-dark' : ''}.webp`, phone ? 540 : 1280)
        await context.close()
      })))
      console.log('app', id)
    } }))
  } finally { server.kill(); rmSync(dir, { recursive: true, force: true }) }
}
if (what !== 'app') await Promise.all(ids.filter((id) => id !== 'mix').flatMap((id) => [false, true].map(async (dark) => {
  const page = await browser.newPage({ viewport: { width: 1440, height: 860 } })
  page.on('pageerror', (error) => console.log(id, error.message))
  await page.goto(`file://${out}${id}/${dark ? 'dark' : 'index'}.html`)
  await page.waitForTimeout(1800)
  await save(await page.screenshot(), `${out}${id}/shots/site${dark ? '-dark' : ''}.webp`, 960)
  await page.evaluate(() => scrollTo(0, innerHeight * 1.3))
  await page.waitForTimeout(1200)
  await save(await page.screenshot({ clip: { x: 540, y: 420, width: 840, height: 440 } }), `${out}${id}/shots/hills${dark ? '-dark' : ''}.webp`, 960)
  if (process.env.FULL) { await page.emulateMedia({ reducedMotion: 'reduce' }); await page.reload(); await page.waitForTimeout(600); await page.screenshot({ path: `${process.env.FULL}/${id}${dark ? '-dark' : ''}.png`, fullPage: true }) }
  await page.close()
})))
await browser.close()
