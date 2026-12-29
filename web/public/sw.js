// Service worker, which lets the app open without a connection. It only handles
// the app itself. Data is kept and synchronized by the app, see lib/sync.svelte.ts.

const CACHE = 'app'
const EXTRA = ['/icon.svg', '/manifest.webmanifest', '/look.js']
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
  event.waitUntil(fetch('/').then(store))
})
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()))
// Sent by the server, see src/notify.rs. Reminders from the app itself use the same tag.
self.addEventListener('push', (event) => {
  const { title, body, task, tag } = event.data.json()
  event.waitUntil(self.registration.showNotification(title, { body, tag, icon: '/icon.svg', data: { task } }))
})
// Reminders, see lib/reminders.svelte.ts.
self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  const { task } = event.notification.data ?? {}
  event.waitUntil(
    self.clients.matchAll({ type: 'window' }).then(async (all) => {
      const client = all.find(({ url }) => !OTHER_PAGES.test(new URL(url).pathname))
      if (!client) return self.clients.openWindow(task ? `/today?task=${task}` : '/')
      client.postMessage({ task })
      await client.focus()
    }),
  )
})
self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url)
  if (event.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/api/') || OTHER_PAGES.test(url.pathname)) return
  if (event.request.mode === 'navigate') event.respondWith(page(event))
  else event.respondWith(stored(event.request).then((cached) => cached ?? file(event)))
})
