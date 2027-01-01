import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { App, expect, newPerson, startServer, test } from './app'

// Safari's engine doesn't let tests hold back requests that go past a service worker.
test.use({ serviceWorkers: 'block' })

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
    // Ben shares these projects there with Anna.
    const isBen = request.headers.authorization === 'Bearer key-of-ben'
    const allowed = (isBen || request.headers.authorization === 'Bearer secret-token') && !other.refuse
    const projects = [{ id: 'p', name: 'Garden', color: 'green', child_order: 1 }, { id: 'q', name: 'Work', child_order: 2 }]
    const found = everything ? { projects, items: [task('1', 'Rake'), task('2', 'Water'), task('3', 'Report', { project_id: 'q' })] } : { items: other.changes.splice(0) }
    response.writeHead(allowed ? 200 : 401, { 'content-type': 'application/json' })
    response.end(JSON.stringify({ sync_token: 't', user: isBen ? { id: 'b', email: 'ben@example.net' } : { id: 'u', email: 'anna@example.net' }, collaborators: [{ id: 'u', full_name: 'Anna', email: 'anna@example.net' }, { id: 'b', full_name: 'Ben', email: 'ben@example.net' }], collaborator_states: ['p', 'q'].flatMap((project_id) => ['u', 'b'].map((user_id) => ({ project_id, user_id, state: 'active' }))), ...found }))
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
    await section.getByRole('button', { name: 'Sync Todoist…' }).click()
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

    // Changing it asks the other app first, which can take a moment or fail.
    let answer = () => {}
    const waits = new Promise<void>((done) => (answer = done))
    await page.route('**/api/me/sync/look', async (route) => { await waits; await route.abort() }, { times: 1 })
    await section.getByRole('button', { name: 'Change…' }).click()
    await expect(app.dialog.getByRole('progressbar', { name: 'Retrieving details from Todoist…' })).toBeVisible()
    answer()
    await expect(app.dialog.getByRole('alert')).toContainText('no connection')
    await app.dialog.getByRole('button', { name: 'Try again' }).click()
    await expect(app.dialog.getByRole('checkbox', { name: /^Garden/ })).toBeChecked()
    await app.dialog.getByRole('button', { name: 'Cancel' }).click()

    // The bell tells when it stops working, and leads back here.
    other.refuse = true
    await section.getByRole('button', { name: 'Sync now' }).click()
    await expect(section.getByRole('button', { name: 'Enter a new key' })).toBeVisible()
    await page.getByRole('button', { name: 'Notifications, 1 unread' }).click()
    await page.getByRole('button', { name: /^Syncing needs your attention/ }).click()
    await expect(page).toHaveURL(/\/settings\/data$/)

    // Administrators can turn it off for everyone, which they hear about.
    await app.open('/admin/settings', /./)
    await page.getByRole('checkbox', { name: /^Sync with other apps/ }).uncheck()
    await page.getByRole('button', { name: 'Notifications, 1 unread' }).click()
    await page.getByRole('button', { name: /^Syncing is turned off/ }).click()
    await expect(section).toContainText('Turned off')

    await section.getByRole('button', { name: 'Stop syncing…' }).click()
    await app.sure('Stop syncing')
    await expect(section).toHaveCount(0)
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
    await app.open('/settings/data', 'Settings')
    const section = page.getByRole('region', { name: 'Keep in sync' })
    await section.getByRole('button', { name: 'Sync Todoist…' }).click()
    await app.dialog.getByLabel('Paste it here:').fill('secret-token')
    await app.dialog.getByRole('button', { name: 'Continue' }).click()
    // Nothing goes there unless they ask for it, and deleting needs another choice.
    await expect(app.dialog.getByRole('radio', { name: /^From Todoist/ })).toBeChecked()
    await expect(app.dialog.getByRole('checkbox', { name: /^Books/ })).toHaveCount(0)
    await app.dialog.getByRole('radio', { name: /^Both ways/ }).check()
    await expect(app.dialog.getByRole('checkbox', { name: /^Deleted here/ })).not.toBeChecked()
    await app.dialog.getByRole('checkbox', { name: /^Books/ }).check()
    await expect(app.dialog.getByRole('checkbox', { name: /^Projects that I add in Wobbo later/ })).not.toBeChecked()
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

test('syncs with another Wobbo, and tells who is who', async ({ page, browser }) => {
  const [here, there] = await Promise.all([startServer(), startServer()])
  const app = new App(page, here.url)
  const context = await browser.newContext()
  const other = new App(await context.newPage(), there.url)
  try {
    await Promise.all([app.signUp(), other.signUp('Olga', 'olga@example.net')])
    // Bob is on both servers.
    const join = async (owner: App, url: string) => {
      const { token } = await owner.api('POST', '/invites', {})
      const response = await fetch(url + '/api/auth/register', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: 'Bob', email: 'bob@example.com', password: 'a long enough password', invite: token }) })
      expect(response.ok).toBe(true)
    }
    await Promise.all([join(app, here.url), join(other, there.url)])
    const garden = await other.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
    await other.api('POST', `/projects/${garden.id}/members`, { email: 'bob@example.com' })
    const bob = (await other.state()).members[garden.id].find((member) => member.name === 'Bob')!
    await other.addTask('Rake', { project_id: garden.id, assignee_id: bob.id })
    const read = await other.api('POST', '/me/keys', { name: 'Look', access: 'read' })
    const write = await other.api('POST', '/me/keys', { name: 'Sync', access: 'write' })

    await app.open('/settings/data', 'Settings')
    const section = page.getByRole('region', { name: 'Keep in sync' })
    const look = async (key: string) => {
      await section.getByRole('button', { name: 'Sync another Wobbo…' }).click()
      // The protocol is found, and only then there is a place for the key.
      await app.dialog.getByLabel('Address of the other Wobbo').fill(there.url.replace('http://', ''))
      await expect(app.dialog.getByLabel('API key')).toBeHidden()
      await app.dialog.getByRole('button', { name: 'Check' }).click()
      await expect(app.dialog.getByLabel('Address of the other Wobbo')).toHaveValue(there.url)
      await app.dialog.getByLabel('API key').fill(key)
      await app.dialog.getByRole('button', { name: 'Continue' }).click()
    }
    await look(read.token)
    await expect(app.dialog.getByRole('radio', { name: /^Both ways/ })).toBeDisabled()
    await app.dialog.getByRole('button', { name: 'Cancel' }).click()

    // The link opens the form for a key there, ready to use.
    await section.getByRole('button', { name: 'Sync another Wobbo…' }).click()
    await app.dialog.getByLabel('Address of the other Wobbo').fill('127.0.0.1:1')
    await app.dialog.getByRole('button', { name: 'Check' }).click()
    await expect(app.dialog.getByRole('alert')).toContainText('Check the address')
    await app.dialog.getByLabel('Address of the other Wobbo').fill(there.url)
    await page.keyboard.press('Enter')
    const link = app.dialog.getByRole('link', { name: 'Create an API key there' })
    await expect(link).toBeVisible()
    await other.page.goto((await link.getAttribute('href'))!)
    await expect(other.page.getByLabel('Name', { exact: true })).toHaveValue(`Sync with ${new URL(here.url).host}`)
    await expect(other.page.getByRole('radio', { name: /^Read and write/ })).toBeChecked()
    await app.dialog.getByRole('button', { name: 'Cancel' }).click()
    await look(write.token)
    await app.dialog.getByRole('radio', { name: /^Both ways/ }).check()
    await app.dialog.getByRole('button', { name: 'Start syncing' }).click()
    await expect(section).toContainText('In sync')
    await app.savedTask('Rake').toMatchObject({ project_id: garden.id, assignee_id: null })
    await app.addTask('Hoe', { project_id: garden.id })
    await expect.poll(async () => (await other.task('Hoe'))?.project_id, { timeout: 20_000 }).toBe(garden.id)

    await section.getByText('People', { exact: true }).click()
    await expect(section.getByRole('link', { name: 'Share Garden' })).toBeVisible()
    await app.api('POST', `/projects/${garden.id}/members`, { email: 'bob@example.com' })
    await page.reload()
    // The same address, so they are linked by themselves.
    await section.getByRole('button', { name: 'Sync now' }).click()
    await expect.poll(async () => (await app.api('GET', '/me/sync')).people[0].user_id).not.toBeNull()
    await page.reload()
    await section.getByText('People', { exact: true }).click()
    await expect(section.getByLabel('Who Bob is here')).not.toHaveValue('')
    const { members } = await app.state()
    await app.savedTask('Rake').toMatchObject({ assignee_id: members[garden.id].find((member) => member.name === 'Bob')!.id })
  } finally {
    await context.close()
    await Promise.all([here.stop(), there.stop()])
  }
})

test('tells that the other server is in maintenance', async ({ page, browser }) => {
  const [here, there] = [await startServer(), await startServer({ WOBBO_NAME: 'Work' })]
  const app = new App(page, here.url)
  const other = await newPerson(browser, there.url)
  try {
    await app.signUp()
    await other.signUp()
    const { id } = await other.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
    await other.addTask('Rake', { project_id: id })
    const { token } = await other.api('POST', '/me/keys', { name: 'Sync', access: 'write', project_ids: null })
    await app.api('PUT', '/me/sync', { address: there.url, token, projects: [id], new_projects: true, deletes: true, direction: 'both', deletes_there: true })
    await app.open('/settings/data', 'Settings')
    const section = page.getByRole('region', { name: 'Keep in sync' })
    await expect(section).toContainText('In sync')
    await other.api('PATCH', '/admin/options', { maintenance: true })
    await section.getByRole('button', { name: 'Sync now' }).click()
    await expect(section.getByRole('status').filter({ hasText: 'The other server is in maintenance.' })).toBeVisible({ timeout: 15_000 })
    await expect(section).toContainText(/Trying again (soon|in about)/)
    await section.scrollIntoViewIfNeeded()
    await section.screenshot({ path: 'test-results/sync-maintenance.png' })
    await other.api('PATCH', '/admin/options', { maintenance: false })
    await section.getByRole('button', { name: 'Sync now' }).click()
    await expect(section).toContainText('In sync', { timeout: 15_000 })
  } finally {
    await here.stop()
    await there.stop()
    await other.page.context().close()
  }
})

test('shares a project that two people have at the other app, and merges one that is here twice', async ({ page, browser }) => {
  const { other } = await otherApp()
  const server = await startServer({ WOBBO_SYNC_API: other.url })
  const app = new App(page, server.url)
  try {
    await app.signUp()
    await app.api('PUT', '/me/sync', { token: 'secret-token', projects: ['p', 'q'], new_projects: false, deletes: true, direction: 'here' })
    await app.saved((state) => state.tasks.length).toBe(3)
    const garden = (await app.task('Rake'))!.project_id, work = (await app.task('Report'))!.project_id
    // Not at the other app, so this one isn't shared without asking.
    await app.addTask('Secret', { project_id: garden })
    await expect.poll(async () => (await app.api('GET', '/me/sync')).synced_at).not.toBeNull()

    const { token } = await app.api('POST', '/invites')
    const ben = await newPerson(browser, server.url)
    await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(() => {})
    await ben.open('/settings/data', 'Settings')
    const section = ben.page.getByRole('region', { name: 'Keep in sync' })
    await section.getByRole('button', { name: 'Sync Todoist…' }).click()
    await ben.dialog.getByLabel('Paste it here:').fill('key-of-ben')
    await ben.dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(ben.dialog).toContainText('You’ll share this with Anna here too')
    await expect(ben.dialog).toContainText('Anna has this here too. Ask them to share it')
    await ben.dialog.getByRole('button', { name: 'Start syncing' }).click()
    await ben.saved((state) => state.projects.some(({ id }) => id === work)).toBe(true)
    await ben.saved((state) => state.tasks.map(({ content }) => content).sort()).toEqual(['Rake', 'Report', 'Water'])

    // Before there are two.
    const own = (await ben.task('Rake'))!.project_id
    await page.getByRole('button', { name: /^Notifications/ }).click()
    await expect(page.locator('.notices')).toContainText('Ben has this project too. Share it with them')
    await app.api('POST', `/projects/${garden}/members`, { email: 'ben@example.com' })
    await ben.addTask('Dig', { project_id: own })
    await expect(section).toContainText('You have “Garden” twice')
    await ben.page.screenshot({ path: 'test-results/double-settings.png' })
    await ben.page.goto(`${server.url}/project/${garden}`)
    const banner = ben.page.locator('main .banner')
    await expect(banner).toContainText('One is yours and one is of Anna')
    await ben.page.screenshot({ path: 'test-results/double.png' })
    await banner.getByRole('button', { name: 'Merge…' }).click()
    await expect(ben.dialog).toContainText('1 task that is only in yours will move there')
    await expect(ben.dialog).toContainText('2 tasks are in both')
    await ben.page.screenshot({ path: 'test-results/double-question.png' })
    await ben.sure('Merge projects')
    await expect(banner).toHaveCount(0)
    await expect(ben.row('Dig')).toBeVisible()
    await expect(ben.row('Secret')).toBeVisible()
    await app.saved((state) => state.tasks.filter(({ project_id }) => project_id === garden).map(({ content }) => content).sort()).toEqual(['Dig', 'Rake', 'Secret', 'Water'])
    await ben.page.context().close()
  } finally {
    await server.stop()
    other.stop()
  }
})

test('offers to merge what someone imported before as part of setting up', async ({ page, browser }) => {
  const { other } = await otherApp()
  const server = await startServer({ WOBBO_SYNC_API: other.url })
  const app = new App(page, server.url)
  try {
    await app.signUp()
    await app.api('PUT', '/me/sync', { token: 'secret-token', projects: ['p', 'q'], new_projects: false, deletes: true, direction: 'here' })
    await app.saved((state) => state.tasks.length).toBe(3)
    await expect.poll(async () => (await app.api('GET', '/me/sync')).synced_at).not.toBeNull()

    const { token } = await app.api('POST', '/invites')
    const ben = await newPerson(browser, server.url)
    await ben.signUp('Ben', 'ben@example.com', `/invite/${token}`).catch(() => {})
    await ben.open('/settings/data', 'Settings')
    const project = (key: string, name: string, tasks: string[][]) => ({ id: crypto.randomUUID(), key, name, inbox: false, color: 'green', layout: 'list', archived: false, sections: [], tasks: tasks.map(([source, content]) => ({ task: { content }, comments: [], ...(source && { source }) })) })
    await ben.api('POST', '/import', { projects: [project('csv:p', 'Garden', [['1', 'Rake'], ['2', 'Water'], ['', 'Dig']]), project('csv:q', 'Work', [['3', 'Report']])], labels: [] })
    await ben.saved((state) => state.tasks.length).toBe(4)

    const section = ben.page.getByRole('region', { name: 'Keep in sync' })
    await section.getByRole('button', { name: 'Sync Todoist…' }).click()
    await ben.dialog.getByLabel('Paste it here:').fill('key-of-ben')
    await ben.dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(ben.dialog.getByText('Anna has this here too. You can merge them in the next step')).toHaveCount(2)
    await ben.page.screenshot({ path: 'test-results/merge-1-choose.png' })
    await ben.dialog.getByRole('button', { name: 'Start syncing' }).click()
    await expect(ben.dialog).toContainText('You have “Garden” twice')
    await expect(ben.dialog).toContainText('You have “Work” twice')
    await ben.page.screenshot({ path: 'test-results/merge-2-step.png' })
    await ben.dialog.getByRole('button', { name: 'Merge…' }).first().click()
    await expect(ben.dialog.last()).toContainText('1 task that is only in yours will move there')
    await ben.page.screenshot({ path: 'test-results/merge-3-question.png' })
    await ben.sure('Merge projects')
    await expect(ben.dialog).toHaveCount(1)
    await expect(ben.dialog).not.toContainText('Garden')
    await ben.dialog.getByRole('button', { name: 'Merge…' }).click()
    await ben.sure('Merge projects')
    // Nothing is left to do.
    await expect(ben.dialog).toHaveCount(0)
    await expect(section).toContainText('In sync')
    await ben.saved((state) => state.projects.filter(({ is_inbox, archived }) => !is_inbox && !archived).length).toBe(2)
    await app.saved((state) => state.tasks.map(({ content }) => content).sort()).toEqual(['Dig', 'Rake', 'Report', 'Water'])
    await ben.page.getByRole('link', { name: /^Garden/ }).first().click()
    await expect(ben.row('Dig')).toBeVisible()
    await ben.page.screenshot({ path: 'test-results/merge-4-after.png' })
    await ben.page.context().close()
  } finally {
    await server.stop()
    other.stop()
  }
})
