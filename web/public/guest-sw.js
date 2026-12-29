// Service worker for guest links, which lets those open in a shop without
// reception. It has nothing to do with the app, see sw.js for that. What is on the
// list is kept by the page itself, see src/shared/guest.svelte.ts.

const CACHE = 'guest'
/** The page is the same for all links, and links are secret, so it's kept without one. */
const PAGE = '/shared/'
const TIMEOUT_MS = 2500

const filesOf = (html) => [...html.matchAll(/(?:src|href)="(\/(?:assets\/[^"]+|icon\.svg))"/g)].map((match) => match[1])
/** The browser may have cleaned up or blocked its storage, which must not keep the page from opening. */
const stored = (request) => caches.match(request, { cacheName: CACHE }).catch(() => undefined)

async function store(response) {
  const html = await response.clone().text()
  const files = filesOf(html)
  // Something else answered, such as a login page of a proxy.
  if (!files.some((file) => file.startsWith('/assets/'))) return
  const cache = await caches.open(CACHE)
  const known = (await cache.keys()).map((request) => new URL(request.url).pathname)
  // Get everything before switching over, or the page could end up incomplete.
  await cache.addAll(files.filter((file) => !known.includes(file)))
  await cache.put(PAGE, response)
  await Promise.all(known.filter((path) => path !== PAGE && !files.includes(path)).map((path) => cache.delete(path)))
}

async function page(event) {
  const cached = await stored(PAGE)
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

self.addEventListener('install', (event) => {
  self.skipWaiting()
  event.waitUntil(fetch(PAGE).then(store))
})
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()))
self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url)
  if (event.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/api/')) return
  if (event.request.mode === 'navigate') event.respondWith(page(event))
  else event.respondWith(stored(event.request).then((cached) => cached ?? fetch(event.request)))
})
