// Service worker, which lets the app open without a connection. It only handles
// the app itself. Data is kept and synchronized by the app, see lib/sync.svelte.ts.

const CACHE = 'app'
const EXTRA = ['/icon.svg', '/icon-192.png', '/manifest.webmanifest', '/manifest-dark.webmanifest', '/look.js']
const TIMEOUT_MS = 4000

/** The scripts and styles of a page, including parts that are only used later. */
const filesOf = (html) => [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map((match) => match[1])
/** The browser may have cleaned up or blocked its storage, which must not keep the app from opening. */
const stored = (request) => caches.match(request).catch(() => undefined)

/**
 * Store the page along with what it uses. Keeps that of the version before too,
 * which may still be open and load more of it.
 */
async function store(response) {
  const html = await response.clone().text()
  const files = filesOf(html)
  // Something else answered, such as a login page of a proxy.
  if (!files.length) return
  const cache = await caches.open(CACHE)
  const known = (await cache.keys()).map((request) => new URL(request.url).pathname)
  const before = await (await cache.match('/'))?.text()
  const missing = [...files, ...EXTRA].filter((file) => !known.includes(file))
  if (html === before && !missing.length) return
  // Get everything before switching over, or the app could end up incomplete.
  await cache.addAll([...new Set([...missing, ...EXTRA])])
  await cache.put('/', response)
  if (html === before) return
  files.push(...filesOf(before ?? ''))
  const old = known.filter((path) => path.startsWith('/assets/') && !path.endsWith('.woff2') && !files.includes(path))
  await Promise.all(old.map((path) => cache.delete(path)))
}

async function page(event) {
  const cached = await stored('/')
  const network = fetch(event.request).then((response) => {
    // Such as to a login page of a proxy, which only works when followed.
    if (response.type === 'opaqueredirect') return response
    if (!response.ok || response.redirected) return cached ?? response
    event.waitUntil(store(response.clone()).catch(() => {}))
    return response
  })
  if (!cached) return network
  // Don't wait long for a poor connection.
  const timeout = new Promise((resolve) => setTimeout(resolve, TIMEOUT_MS, cached))
  return Promise.race([network.catch(() => cached), timeout])
}

/** Pages for people without an account. They are not part of the app, and must not replace it. */
const OTHER_PAGES = /^\/(shared|wall)\//

/** Fonts are only kept once they are used. */
async function file(event) {
  const response = await fetch(event.request)
  if (response.ok && event.request.url.endsWith('.woff2')) {
    const copy = response.clone()
    event.waitUntil(caches.open(CACHE).then((cache) => cache.put(event.request, copy)).catch(() => {}))
  }
  return response
}

self.addEventListener('install', (event) => {
  self.skipWaiting()
  // Requests for data go straight to the server. Those of a page that closes would
  // get lost on their way through here. Not every browser can do this.
  event.waitUntil(Promise.resolve(event.addRoutes?.({ condition: { urlPattern: '/api/*' }, source: 'network' })).catch(() => {}))
  event.waitUntil(fetch('/').then(store))
})
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()))

// Notifications. The server sends them, see src/notify.rs. Without a connection
// the app itself reminds of tasks, see lib/reminders.svelte.ts, with the same tag.

const LOOK = { icon: '/notification.png', badge: '/badge.png' }
const ACTIONS = [{ action: 'done', title: 'Done' }, { action: 'later', title: 'In an hour' }]

async function showPushed({ title, body, tag, task, due, page }) {
  const [shown] = await self.registration.getNotifications({ tag }).catch(() => [])
  // Only silent when it's the same one again, and not for the next day of a repeating task.
  const renotify = !!shown && shown.data?.due !== due
  await self.registration.showNotification(title, { ...LOOK, body, tag, renotify, data: { task, due, page }, actions: due ? ACTIONS : [] })
}

/** A window of the app, if there is one. */
const openWindow = async () =>
  (await self.clients.matchAll({ type: 'window' })).find(({ url }) => !OTHER_PAGES.test(new URL(url).pathname))

async function openFrom({ task, page = '/' }) {
  const client = await openWindow()
  if (!client) return self.clients.openWindow(task ? `/today?task=${task}` : page)
  client.postMessage({ task, page })
  await client.focus()
}

/** Do what was chosen in a notification, also when the app is closed. */
async function answer(action, { title, body, tag, data }) {
  const { task, due } = data
  const now = new Date()
  const today = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((part) => String(part).padStart(2, '0')).join('-')
  const [path, input] = action === 'done'
    ? [`/api/tasks/${task}/complete`, { today, due_date: due.slice(0, 10) }]
    : ['/api/me/notifications/later', { task_id: task }]
  let actions = ACTIONS
  let problem = "That didn't work, as there is no connection."
  try {
    const response = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input) })
    // Something else may answer, such as the login page of a proxy.
    const isOurs = response.headers.has('x-wobbo')
    // It may be gone or done by now, and then nothing is left to do.
    if (isOurs && (response.ok || response.status === 404 || response.status === 400)) return
    const moved = isOurs && response.status === 409
    if (moved) actions = []
    problem = moved ? 'Its date was changed, so it’s still open.' : response.status === 401 ? 'Sign in to do that.' : "That didn't work, the server can't do it right now."
  } catch {
    // The app keeps changes until there is a connection.
    const client = action === 'done' && (await openWindow())
    if (client) return client.postMessage({ done: task, due })
  }
  await self.registration.showNotification(title, { ...LOOK, body: [body, problem].filter(Boolean).join('\n'), tag, data, actions })
}

/** Browsers can change where to send to, and then the server has to know without the app being opened. */
async function renew({ oldSubscription, newSubscription }) {
  const applicationServerKey = oldSubscription?.options.applicationServerKey
  if (!newSubscription && !applicationServerKey) return
  const current = newSubscription ?? (await self.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey }))
  const { endpoint, keys } = current.toJSON()
  await fetch('/api/me/notifications/push', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ endpoint, ...keys }) })
}

self.addEventListener('pushsubscriptionchange', (event) => event.waitUntil(renew(event)))
self.addEventListener('push', (event) => event.waitUntil(showPushed(event.data.json())))
self.addEventListener('notificationclick', (event) => {
  const { action, notification } = event
  notification.close()
  event.waitUntil(action ? answer(action, notification) : openFrom(notification.data ?? {}))
})
self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url)
  if (event.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/api/') || OTHER_PAGES.test(url.pathname)) return
  if (event.request.mode === 'navigate') event.respondWith(page(event))
  else event.respondWith(stored(event.request).then((cached) => cached ?? file(event)))
})
