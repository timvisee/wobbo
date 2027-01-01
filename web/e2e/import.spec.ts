import type { Page } from '@playwright/test'
import { App, expect, startServer, test } from './app'

const API = 'https://api.todoist.com/api/v1'
const HEADERS = { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'authorization,content-type' }

// Safari's engine doesn't let tests answer requests that go past a service worker,
// so these would end up at the real one.
test.use({ serviceWorkers: 'block' })

/** Imitate the other app. Returns what was asked. */
async function imitate(page: Page, items: object[], completed: object[]) {
  const asked: string[] = []
  let busy = true
  await page.context().route(`${API}/**`, async (route) => {
    const request = route.request()
    if (request.method() === 'OPTIONS') return route.fulfill({ headers: HEADERS })
    const url = new URL(request.url())
    asked.push(`${request.method()} ${url.pathname.replace('/api/v1', '')}`)
    const answer = (json: object, status = 200) => route.fulfill({ json, status, headers: HEADERS })
    if (request.headers().authorization !== 'Bearer secret-token') return answer({ error: 'Invalid token' }, 401)
    if (url.pathname.endsWith('/sync')) return answer({
      user: { id: 'u', joined_at: new Date(Date.now() - 100 * 86_400_000).toISOString() },
      projects: [{ id: 'p', name: 'Garden', color: 'green', child_order: 1 }, { id: 'q', name: 'Work', child_order: 2 }],
      sections: [], labels: [{ id: 'l', name: 'outside', color: 'blue' }], collaborators: [], notes: [{ item_id: '1', content: 'With gloves' }], items,
    })
    if (url.pathname.endsWith('/projects/archived')) return answer({ results: [{ id: 'z', name: 'Old house' }], next_cursor: null })
    if (url.pathname.endsWith('/tasks')) return answer({ results: [{ id: '8', project_id: 'z', content: 'Sell it' }], next_cursor: null })
    if (url.pathname.endsWith('/sections')) return answer({ results: [], next_cursor: null })
    // Too fast once.
    if (busy) {
      busy = false
      return answer({ error_extra: { retry_after: 1 } }, 429)
    }
    const [since, until] = ['since', 'until'].map((name) => url.searchParams.get(name)!)
    const found = completed.filter((task) => (task as { completed_at: string }).completed_at >= since && (task as { completed_at: string }).completed_at < until)
    const at = Number(url.searchParams.get('cursor') ?? 0)
    return answer({ items: found.slice(at, at + 1), next_cursor: at + 1 < found.length ? String(at + 1) : null })
  })
  return asked
}

test('imports from an account, and again without duplicates', async ({ app }) => {
  const { page, dialog } = app
  const ago = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString().replace(/\.\d+/, '')
  const items = [
    { id: '1', project_id: 'p', content: 'Rake', priority: 4, labels: ['outside'], checked: false },
    { id: '2', project_id: 'p', parent_id: '1', content: 'Leaves', checked: false },
    { id: '3', project_id: 'q', content: 'Report', checked: false },
  ]
  const completed: object[] = [
    { id: '5', project_id: 'p', content: 'Mow', completed_at: ago(3) },
    { id: '6', project_id: 'p', content: 'Sow', completed_at: ago(4) },
    { id: '7', project_id: 'p', content: 'Dig', completed_at: ago(95) },
  ]
  const asked = await imitate(page, items, completed)
  const toServer: string[] = []
  page.on('request', (request) => request.url().startsWith(app.url) && toServer.push(`${JSON.stringify(request.headers())}${request.postData() ?? ''}`))
  const load = async (token = 'secret-token') => {
    await page.getByRole('button', { name: 'From Todoist…' }).click()
    await expect(dialog.getByRole('link', { name: /API token/ })).toHaveAttribute('href', /^https:.*developer$/)
    await dialog.getByLabel('Paste it here:').fill(token)
    await dialog.getByRole('button', { name: 'Continue' }).click()
  }
  await app.open('/settings/data', 'Settings')
  await load('wrong')
  await expect(dialog.getByRole('alert')).toContainText('isn’t accepted')
  await dialog.getByRole('button', { name: 'Cancel' }).click()

  await load()
  await expect(dialog.getByRole('checkbox', { name: /Garden/ })).toBeChecked()
  await expect(dialog.getByText('5 tasks', { exact: true })).toBeVisible()
  await dialog.getByRole('checkbox', { name: /Work/ }).uncheck()
  await dialog.getByLabel('Add labels to all new tasks').check()
  await dialog.getByRole('button', { name: 'Labels for new tasks: imported' }).click()
  await dialog.getByRole('button', { name: 'imported', exact: true }).click()
  await dialog.getByLabel('Find or create a label').fill('from elsewhere')
  await dialog.getByRole('button', { name: 'Create @from-elsewhere' }).click()
  await page.keyboard.press('Escape')
  await expect(dialog.getByRole('button', { name: 'Labels for new tasks: from-elsewhere' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Import 5 tasks' }).click()
  await expect(page.getByText('5 tasks imported')).toBeVisible()
  await page.getByRole('button', { name: 'Done' }).click()
  await app.savedTask('Rake').toMatchObject({ priority: 1, labels: expect.arrayContaining(['outside', 'from-elsewhere']), comment_count: 1 })
  const state = await app.state()
  expect(state.projects.map(({ name }) => name).sort()).toEqual(['Garden', 'Inbox'])
  expect(state.labels.map(({ name, color }) => [name, color])).toEqual([['outside', 'blue']])
  expect(state.tasks.filter(({ completed_at }) => !completed_at)).toHaveLength(2)
  expect((await app.api('GET', '/stats')).total).toBe(3)
  await app.open('/label/from-elsewhere', '@from-elsewhere')
  await expect(app.row('Leaves')).toBeVisible()
  await app.open('/settings/data', 'Settings')

  // Again, after something was completed there and something else was added.
  completed.push({ ...items.pop()!, completed_at: ago(0) }, { ...items.pop()!, completed_at: ago(0) })
  items.push({ id: '9', project_id: 'p', content: 'Prune', checked: false })
  await load()
  await expect(dialog.getByText(/adds 1 task that isn’t here and completes 1 task/)).toBeVisible()
  await dialog.getByRole('checkbox', { name: /Work/ }).uncheck()
  await dialog.getByRole('button', { name: 'Import 2 tasks' }).click()
  await app.saved((state) => state.tasks.filter(({ completed_at }) => !completed_at).map(({ content }) => content).sort()).toEqual(['Prune', 'Rake'])
  expect((await app.state()).projects).toHaveLength(2)
  // This time without a label.
  await app.savedTask('Prune').toMatchObject({ labels: [] })

  expect(asked.filter((request) => !request.startsWith('GET') && request !== 'POST /sync')).toEqual([])
  expect(asked.some((request) => request.includes('archived'))).toBe(false)
  // The token stays out of our server, and isn't kept.
  expect(toServer.join()).not.toContain('secret-token')
  expect(await page.evaluate(() => JSON.stringify({ ...localStorage, ...sessionStorage }))).not.toContain('secret-token')
})

test('importing again can take over what changed and moved', async ({ app }) => {
  const { page, dialog } = app
  const items: Record<string, unknown>[] = [
    { id: 'task-0001', project_id: 'p', content: 'Rake', labels: ['outside'], checked: false },
    { id: 'task-0002', project_id: 'p', content: 'Call', checked: false },
    { id: 'task-0003', project_id: 'q', content: 'Report', checked: false },
  ]
  await imitate(page, items, [])
  await app.open('/settings/data', 'Settings')
  const load = async () => {
    await page.getByRole('button', { name: 'From Todoist…' }).click()
    await dialog.getByLabel('Paste it here:').fill('secret-token')
    await dialog.getByRole('button', { name: 'Continue' }).click()
  }
  const toggle = dialog.getByRole('checkbox', { name: /Also update tasks/ })
  await load()
  await expect(dialog.getByRole('button', { name: 'Import 3 tasks' })).toBeEnabled()
  await expect(toggle).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Import 3 tasks' }).click()
  await expect(page.getByText('3 tasks imported')).toBeVisible()
  await page.getByRole('button', { name: 'Done' }).click()

  Object.assign(items[0], { content: 'Rake it all', due: { date: '2031-05-06' } })
  items[1].project_id = 'q'
  await load()
  await expect(toggle).not.toBeChecked()
  await expect(dialog.getByRole('checkbox', { name: /Garden/ })).not.toBeChecked()
  await expect(dialog.getByText('There is nothing new.')).toHaveCount(2)
  await toggle.check()
  await expect(dialog.getByRole('checkbox', { name: /Garden/ })).toBeChecked()
  await expect(dialog.getByText('Importing updates 1 task.')).toHaveCount(2)
  await dialog.getByLabel('Add labels to all new tasks').check()
  await dialog.getByRole('button', { name: 'Import 2 tasks' }).click()
  await app.savedTask('Rake it all').toMatchObject({ due_date: '2031-05-06', labels: ['outside'] })
  const state = await app.state()
  expect(state.tasks).toHaveLength(3)
  const work = state.projects.find(({ name }) => name === 'Work')!
  expect(state.tasks.find(({ content }) => content === 'Call')).toMatchObject({ project_id: work.id, labels: [] })
})

test('importing from an account can leave things out, and be stopped', async ({ app }) => {
  const { page, dialog } = app
  const asked = await imitate(page, [{ id: '1', project_id: 'p', content: 'Rake', labels: ['outside'] }], [])
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'From Todoist…' }).click()
  await dialog.getByLabel('Paste it here:').fill('secret-token')
  await dialog.getByRole('checkbox', { name: /Completed tasks/ }).uncheck()
  await dialog.getByRole('checkbox', { name: /Labels/ }).uncheck()
  await dialog.getByRole('checkbox', { name: /Archived projects/ }).check()
  await dialog.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByRole('checkbox', { name: /Old house/ })).toBeChecked()
  expect(asked.some((request) => request.includes('completed'))).toBe(false)
  await dialog.getByRole('button', { name: /^Import 2 tasks/ }).click()
  await app.savedTask('Rake').toMatchObject({ labels: [] })
  const state = await app.state()
  expect(state.projects.find(({ name }) => name === 'Old house')?.archived).toBe(true)
  await dialog.getByRole('button', { name: 'Done' }).click()

  // Closing while it loads.
  await page.context().route(`${API}/**`, () => {})
  await page.getByRole('button', { name: 'From Todoist…' }).click()
  await dialog.getByLabel('Paste it here:').fill('secret-token')
  await dialog.getByRole('button', { name: 'Continue' }).click()
  await expect(dialog.getByText('Loading projects and tasks…')).toBeVisible()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)
})

test('imports a file of Google Tasks', async ({ app }) => {
  const { page, dialog } = app
  const file = (tasks: object[]) => ({ name: 'Tasks.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ kind: 'tasks#taskLists', items: [{ id: 'L', title: 'Errands', items: tasks }] })) })
  const open = [{ id: 'a', title: 'Shop', status: 'needsAction' }, { id: 'b', title: 'Milk', parent: 'a', status: 'needsAction' }]
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'From Google Tasks…' }).click()
  await expect(dialog.getByRole('link', { name: 'Open Google Takeout' })).toHaveAttribute('href', 'https://takeout.google.com/')
  const chooser = page.waitForEvent('filechooser')
  await dialog.getByRole('button', { name: 'Choose the file' }).click()
  await (await chooser).setFiles(file([...open, { id: 'c', title: 'Post', status: 'completed', completed: '2026-12-02T10:00:00Z' }]))
  await dialog.getByRole('button', { name: 'Import 3 tasks' }).click()
  await expect(page.getByText('3 tasks imported')).toBeVisible()
  await page.getByRole('button', { name: 'Done' }).click()
  await expect(dialog).toHaveCount(0)
  expect((await app.api('GET', '/stats')).total).toBe(1)
  // A newer file.
  await page.getByLabel('Files to import').setInputFiles(file([open[0], { ...open[1], status: 'completed', completed: '2026-12-03T10:00:00Z' }]))
  await expect(dialog.getByText(/Importing completes 1 task/)).toBeVisible()
  await dialog.getByRole('button', { name: 'Import 1 task' }).click()
  await app.saved((state) => state.tasks.filter(({ completed_at }) => !completed_at).map(({ content }) => content)).toEqual(['Shop'])
})

test('the number of tasks stays in its place while loading', async ({ app }) => {
  const { page, dialog } = app
  await imitate(page, [], [])
  // Every page has more, for two periods at the same time.
  const release: (() => void)[] = []
  let answers = 0
  await page.context().route(`${API}/tasks/completed/**`, async (route) => {
    if (++answers > 4) await new Promise<void>((resolve) => release.push(resolve))
    const items = Array.from({ length: answers > 4 ? 600 : 7 }, () => ({}))
    await route.fulfill({ headers: HEADERS, json: { items, next_cursor: 'more' } }).catch(() => {})
  })
  await app.open('/settings/data', 'Settings')
  await page.getByRole('button', { name: 'From Todoist…' }).click()
  await dialog.getByLabel('Paste it here:').fill('secret-token')
  await dialog.getByRole('button', { name: 'Continue' }).click()
  const status = dialog.getByRole('progressbar', { name: 'Loading completed tasks…' })
  const end = async (text: string) => {
    const box = (await status.getByText(text, { exact: true }).boundingBox())!
    return [box.x + box.width, box.y].map(Math.round)
  }
  await expect(status.getByText('28', { exact: true })).toBeVisible()
  const before = await end('28')
  await expect.poll(() => release.length).toBe(2)
  for (const next of release.splice(0)) next()
  await expect.poll(() => release.length).toBe(2)
  for (const next of release.splice(0)) next()
  await expect(status.getByText('2,428', { exact: true })).toBeVisible()
  expect(await end('2,428')).toEqual(before)
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)
})

test('shows how far a large import is', async ({ app }) => {
  const { page, dialog } = app
  await app.open('/settings/data', 'Settings')
  const buffer = Buffer.from(Array.from({ length: 3000 }, (_, i) => `- [ ] Task ${i}`).join('\n'))
  await page.getByLabel('Files to import').setInputFiles({ name: 'long.md', mimeType: 'text/markdown', buffer })
  await dialog.getByRole('button', { name: 'Import 3000 tasks' }).click()
  await expect(dialog.getByRole('progressbar', { name: 'Importing' })).toBeVisible()
  await expect(dialog.getByText(/^[\d.,]+ of 3000 tasks$/)).toBeVisible()
  await expect(page.getByText('3000 tasks imported')).toBeVisible({ timeout: 40_000 })
  await page.getByRole('button', { name: 'Done' }).click()
  await expect(dialog).toHaveCount(0)
})

test('imports from another Wobbo with a key', async ({ page, browser }) => {
  const [here, there] = await Promise.all([startServer(), startServer()])
  const app = new App(page, here.url)
  const context = await browser.newContext()
  const other = new App(await context.newPage(), there.url)
  const { dialog } = app
  try {
    await Promise.all([app.signUp(), other.signUp('Olga', 'olga@example.net')])
    const garden = await other.api('POST', '/projects', { name: 'Garden', color: 'green', layout: 'list' })
    await other.addTask('Rake', { project_id: garden.id })
    await app.open('/settings/data', 'Settings')
    await page.getByRole('button', { name: 'From another Wobbo…' }).click()
    await dialog.getByLabel('Address of the other Wobbo').fill('127.0.0.1:1')
    await dialog.getByRole('button', { name: 'Check' }).click()
    await expect(dialog.getByRole('alert')).toContainText('Check the address')
    await expect(dialog.getByLabel('API key')).toBeHidden()
    await dialog.getByLabel('Address of the other Wobbo').fill(there.url.replace('http://', ''))
    await page.keyboard.press('Enter')

    // The link opens a form that is filled in already.
    const link = dialog.getByRole('link', { name: 'Create an API key there' })
    await expect(link).toBeVisible()
    await other.page.goto((await link.getAttribute('href'))!)
    await expect(other.page.getByLabel('Name', { exact: true })).toHaveValue(`Import to ${new URL(here.url).host}`)
    await expect(other.page.getByRole('radio', { name: /^Read Can look/ })).toBeChecked()
    await expect(other.page.getByLabel('Expires').locator('option:checked')).toHaveText('In 15 minutes')
    await other.page.getByRole('button', { name: 'Create key' }).click()
    const key = await other.page.getByLabel('API key', { exact: true }).inputValue()

    await dialog.getByLabel('API key').fill('wrong')
    await dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(dialog.getByRole('alert')).toContainText('isn\'t accepted')
    await dialog.getByLabel('API key').fill(key)
    await dialog.getByRole('button', { name: 'Continue' }).click()
    await expect(dialog.getByRole('checkbox', { name: /Garden/ })).toBeChecked()
    await dialog.getByRole('button', { name: /^Import 1 task/ }).click()
    await expect(page.getByText('1 task imported')).toBeVisible()
    await page.getByRole('button', { name: 'Done' }).click()
    await expect.poll(async () => (await app.state()).tasks.map(({ content }) => content)).toContain('Rake')
  } finally {
    await context.close()
    await Promise.all([here.stop(), there.stop()])
  }
})
