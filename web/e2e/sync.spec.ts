import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { App, expect, startServer, test } from './app'

/** Imitates the other app. `changes` is what it tells the next time. */
async function otherApp() {
  const other = { url: '', changes: [] as object[], sent: [] as { type: string; args: Record<string, unknown> }[], refuse: false, stop: () => {} }
  const task = (id: string, content: string, more = {}) => ({ id, project_id: 'p', content, checked: false, ...more })
  const server = createServer(async (request, response) => {
    let body = ''
    for await (const part of request) body += part
    const commands = new URLSearchParams(body).get('commands')
    if (commands) {
      const all = JSON.parse(commands) as { type: string; uuid: string; temp_id?: string; args: Record<string, unknown> }[]
      other.sent.push(...all)
      response.writeHead(200, { 'content-type': 'application/json' })
      const ids = all.flatMap(({ temp_id }) => (temp_id ? [[temp_id, `real-${temp_id}`]] : []))
      response.end(JSON.stringify({ sync_status: Object.fromEntries(all.map(({ uuid }) => [uuid, 'ok'])), temp_id_mapping: Object.fromEntries(ids) }))
      return
    }
    const everything = new URLSearchParams(body).get('sync_token') === '*'
    const allowed = request.headers.authorization === 'Bearer secret-token' && !other.refuse
    const projects = [{ id: 'p', name: 'Garden', color: 'green', child_order: 1 }, { id: 'q', name: 'Work', child_order: 2 }]
    const found = everything ? { projects, items: [task('1', 'Rake'), task('2', 'Water'), task('3', 'Report', { project_id: 'q' })] } : { items: other.changes.splice(0) }
    response.writeHead(allowed ? 200 : 401, { 'content-type': 'application/json' })
    response.end(JSON.stringify({ sync_token: 't', user: { id: 'u', email: 'anna@example.net' }, ...found }))
  }).listen(0, '127.0.0.1')
  await new Promise((done) => server.once('listening', done))
  other.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  other.stop = () => void server.close()
  return { other, task }
}

test('keeps projects in sync with an account at another app', async ({ page }) => {
  const { other, task } = await otherApp()
  const server = await startServer({ WOBBO_SYNC_API: other.url })
  const app = new App(page, server.url)
  try {
    await app.signUp()
    await app.open('/settings/data', 'Settings')
    const section = page.getByRole('region', { name: 'Keep in sync' })
    // Only for who wants it.
    await expect(page.getByRole('heading', { name: 'Import' })).toBeVisible()
    await expect(section).toHaveCount(0)
    await app.open('/settings', 'Settings')
    await page.getByRole('checkbox', { name: /^Keep in sync/ }).check()
    await app.saved((state) => state.user.settings.feature_sync).toBe(true)
    await app.open('/settings/data', 'Settings')

    await section.getByRole('button', { name: 'Set up…' }).click()
    await app.dialog.getByLabel('Paste it here:').fill('wrong')
    await app.dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(app.dialog.getByRole('alert')).toContainText('isn\'t accepted')
    await app.dialog.getByLabel('Paste it here:').fill('secret-token')
    await app.dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(app.dialog).toContainText('2 tasks')
    await app.dialog.getByRole('checkbox', { name: /^Work/ }).uncheck()
    await app.dialog.getByRole('button', { name: 'Start syncing' }).click()
    await expect(app.dialog).toHaveCount(0)
    await expect(section).toContainText('In sync')
    await expect(section.getByRole('link', { name: 'Garden' })).toBeVisible()
    await app.saved((state) => state.tasks.map(({ content }) => content).sort()).toEqual(['Rake', 'Water'])

    other.changes.push(task('1', 'Rake', { checked: true }), task('4', 'Mow'))
    await section.getByRole('button', { name: 'Sync now' }).click()
    await app.saved((state) => state.tasks.map(({ content }) => content).sort()).toEqual(['Mow', 'Water'])
    await section.getByText('Recent changes').click()
    await expect(section).toContainText('Tasks: 1 added, 1 completed')

    // The bell tells when it stops working, and leads back here.
    other.refuse = true
    await section.getByRole('button', { name: 'Sync now' }).click()
    await expect(section.getByRole('button', { name: 'Enter a new key' })).toBeVisible()
    await page.getByRole('button', { name: 'Notifications, 1 unread' }).click()
    await page.getByRole('button', { name: /^Syncing needs your attention/ }).click()
    await expect(page).toHaveURL(/\/settings\/data$/)

    await section.getByRole('button', { name: 'Stop syncing…' }).click()
    await app.sure('Stop syncing')
    await expect(section.getByRole('button', { name: 'Set up…' })).toBeVisible()
    await app.saved((state) => state.tasks.length).toBe(2)
  } finally {
    await server.stop()
    other.stop()
  }
})

test('sends changes to an account at another app', async ({ page }) => {
  const { other } = await otherApp()
  const server = await startServer({ WOBBO_SYNC_API: other.url })
  const app = new App(page, server.url)
  try {
    await app.signUp()
    await app.api('POST', '/projects', { name: 'Books', color: 'red', layout: 'list' })
    await app.open('/settings', 'Settings')
    await page.getByRole('checkbox', { name: /^Keep in sync/ }).check()
    await app.saved((state) => state.user.settings.feature_sync).toBe(true)
    await app.open('/settings/data', 'Settings')
    const section = page.getByRole('region', { name: 'Keep in sync' })
    await section.getByRole('button', { name: 'Set up…' }).click()
    await app.dialog.getByLabel('Paste it here:').fill('secret-token')
    await app.dialog.getByRole('button', { name: 'Continue' }).click()
    // Nothing goes there unless they ask for it, and deleting needs another choice.
    await expect(app.dialog.getByRole('radio', { name: /^From Todoist/ })).toBeChecked()
    await expect(app.dialog.getByRole('checkbox', { name: /^Books/ })).toHaveCount(0)
    await app.dialog.getByRole('radio', { name: /^Both ways/ }).check()
    await expect(app.dialog.getByRole('checkbox', { name: /^Deleted here/ })).not.toBeChecked()
    await app.dialog.getByRole('checkbox', { name: /^Books/ }).check()
    await app.dialog.getByRole('button', { name: 'Start syncing' }).click()
    await expect(section).toContainText('Both ways')
    await app.saved((state) => state.tasks.length).toBe(3)
    await expect.poll(() => other.sent.map(({ type }) => type), { timeout: 15_000 }).toEqual(['project_add'])

    const rake = (await app.state()).tasks.find(({ content }) => content === 'Rake')!
    await app.api('PATCH', `/tasks/${rake.id}`, { content: 'Rake it' })
    await expect.poll(() => other.sent.at(-1), { timeout: 15_000 }).toMatchObject({ type: 'item_update', args: { id: '1', content: 'Rake it' } })
    await expect(section).toContainText('In sync')
  } finally {
    await server.stop()
    other.stop()
  }
})
