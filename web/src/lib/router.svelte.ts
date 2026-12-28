// A small router on top of the history API. The open task is kept in the query
// so it can be linked to, and closes with the back button.

const read = () => ({
  path: location.pathname,
  task: new URLSearchParams(location.search).get('task'),
})

export const route = $state(read())

const update = () => Object.assign(route, read())
addEventListener('popstate', update)

export function go(path: string, replace = false) {
  history[replace ? 'replaceState' : 'pushState'](null, '', path)
  update()
}

export function openTask(id: string | null) {
  go(id ? `${route.path}?task=${id}` : route.path, route.task !== null)
}

/** Handle clicks on links to other pages of the app. */
export function onLinkClick(event: MouseEvent) {
  if (event.defaultPrevented || event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  const link = (event.target as Element).closest?.('a')
  if (!link || link.target || link.origin !== location.origin || link.pathname.startsWith('/api/')) return
  event.preventDefault()
  go(link.pathname + link.search)
}
