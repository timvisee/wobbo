// Takes the pictures of the apps for the tour, see tour.mjs and docs/development.md.
//   node screenshots/tour-phones.mjs android|iphone [names of stops]
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { chromium } from '@playwright/test'
import { save } from './tour-pictures.mjs'
import { PASSWORD, ROOMS } from './tour.mjs'

const [device, ...only] = process.argv.slice(2)
const SERVER = process.env.TOUR_SERVER ?? 'http://127.0.0.1:4010'
const run = (file, ...args) => execFileSync(file, args, { maxBuffer: 64e6, stdio: ['ignore', 'pipe', 'pipe'] })

const login = await fetch(`${SERVER}/api/auth/login`, {
  method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ email: 'robin@example.com', password: PASSWORD }),
})
if (!login.ok) throw Error(`Can't sign in to ${SERVER}, which should have the examples of \`wobbo demo\``)
const session = login.headers.get('set-cookie').match(/session=([^;]+)/)[1]
const state = await (await fetch(`${SERVER}/api/state`, { headers: { cookie: `session=${session}` } })).json()
function path(page) {
  const [kind, name] = page.split(':')
  if (kind === 'project') return `/project/${state.projects.find((project) => project.name === name).id}`
  if (kind === 'task') return `/task/${state.tasks.find((task) => task.content === name).id}`
  return page
}

const ADB = process.env.ADB ?? join(process.env.ANDROID_HOME ?? join(homedir(), 'Android/Sdk'), 'platform-tools/adb')
const ANDROID_APP = process.env.TOUR_APP ?? 'com.timvisee.wobbo.beta'
const adb = (...args) => run(ADB, 'shell', ...args).toString()
const bar = (...extra) => adb('am', 'broadcast', '-a', 'com.android.systemui.demo', '-e', 'command', ...extra)
// The bar and the camera of a real phone with a screen of this size, as the time is in the corner otherwise.
const SHAPE = ['com.android.internal.emulation.pixel_8', 'com.android.systemui.emulation.pixel_8']
const android = {
  async start() {
    for (const overlay of SHAPE) adb('cmd', 'overlay', 'enable', overlay)
    await sleep(3000)
    // The bar only gets its new height once something else changes too.
    adb('cmd', 'uimode', 'night', 'yes')
    await sleep(2000)
    adb('settings', 'put', 'global', 'sysui_demo_allowed', '1')
    bar('enter')
    bar('clock', '-e', 'hhmm', '0941')
    bar('network', '-e', 'wifi', 'show', '-e', 'level', '4', '-e', 'fully', 'true')
    bar('network', '-e', 'mobile', 'hide')
    bar('battery', '-e', 'level', '100', '-e', 'plugged', 'false')
    bar('notifications', '-e', 'visible', 'false')
  },
  stop() {
    bar('exit')
    for (const overlay of SHAPE) adb('cmd', 'overlay', 'disable', overlay)
  },
  theme(dark) { adb('cmd', 'uimode', 'night', dark ? 'yes' : 'no') },
  async open(page) {
    adb('am', 'force-stop', ANDROID_APP)
    adb('am', 'start', '-a', 'com.timvisee.wobbo.OPEN', '-n', `${ANDROID_APP}/com.timvisee.wobbo.MainActivity`, '--es', 'page', page)
    await sleep(3000)
    adb('uiautomator', 'dump', '/sdcard/tour.xml')
    if (adb('cat', '/sdcard/tour.xml').includes('Address of the server')) throw Error('Sign in to the app first')
  },
  async tap(text) {
    adb('uiautomator', 'dump', '/sdcard/tour.xml')
    const nodes = adb('cat', '/sdcard/tour.xml').split('<node ').map((node) => ({
      names: [...node.matchAll(/(?:text|content-desc)="([^"]*)"/g)].map((match) => match[1].replaceAll('&amp;', '&')),
      bounds: node.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)?.slice(1).map(Number),
    }))
    const found = nodes.find(({ names }) => names.includes(text))
    if (!found) throw Error(`There is no ${text}`)
    const [left, top, right, bottom] = found.bounds
    adb('input', 'tap', `${(left + right) / 2}`, `${(top + bottom) / 2}`)
    await sleep(1200)
  },
  async type(text) { adb('input', 'text', `'${text.replaceAll(' ', '%s')}'`); await sleep(1500) },
  picture() { return run(ADB, 'exec-out', 'screencap', '-p') },
}

const PHONE = process.env.TOUR_IPHONE ?? 'wobbo'
const sim = (...args) => run('x86sim', '--phone', PHONE, ...args).toString()
const dir = mkdtempSync(join(tmpdir(), 'wobbo-tour-'))
const iphone = {
  start() { sim('status_bar', 'override', '--time', '9:41', '--dataNetwork', 'wifi', '--wifiBars', '3', '--cellularBars', '4') },
  stop() { sim('status_bar', 'clear') },
  theme(dark) { sim('ui', 'appearance', dark ? 'dark' : 'light') },
  async open(page) {
    sim('launch', '--terminate-running-process', '--env', `WOBBO_SERVER=${SERVER}`, '--env', `WOBBO_SESSION=${session}`, 'com.timvisee.wobbo')
    sim('wait-for', 'Browse', '--timeout', '30')
    await sleep(1500)
    if (page !== '/today') sim('openurl', `com.timvisee.wobbo:/open?${new URLSearchParams({ server: SERVER, page })}`)
    await sleep(2500)
  },
  async tap(text) { sim('tap', text, '--after', 'none'); await sleep(1500) },
  async type(text) { sim('type', text); await sleep(1500) },
  picture() {
    const file = join(dir, 'picture.png')
    sim('screenshot', file)
    return readFileSync(file)
  },
}

const phone = { android, iphone }[device]
if (!phone) throw Error('Which one, android or iphone?')
const browser = await chromium.launch()
const blank = await browser.newPage()
const failed = []
await phone.start()
try {
  for (const stop of ROOMS.flatMap((room) => room.stops)) {
    const way = stop[device]
    if (!way || (only.length && !only.includes(stop.id))) continue
    try {
      // Opened again for each of them, as not everything that's open follows a change.
      for (const dark of [false, true]) {
        phone.theme(dark)
        await phone.open(path(way.page))
        for (const text of way.tap ?? []) await phone.tap(text)
        if (way.type) await phone.type(way.type)
        await save(blank, phone.picture(), device, stop.id, dark)
      }
      console.log(stop.id)
    } catch (error) {
      failed.push(stop.id)
      console.error(stop.id, 'failed:', error.message.split('\n')[0])
    }
  }
} finally {
  phone.theme(false)
  phone.stop()
  await browser.close()
  rmSync(dir, { recursive: true })
}
if (failed.length) process.exitCode = 1
