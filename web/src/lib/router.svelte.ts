// A small router on top of the history API. The open task is kept in the query
// so it can be linked to, and closes with the back button.

import { closeTop } from './touch'

const read = () => ({
  path: location.pathname,
  task: new URLSearchParams(location.search).get('task'),
  /** What to look for in the completed tasks. */
  find: new URLSearchParams(location.search).get('find'),
})

export const route = $state(read())

const update = () => Object.assign(route, read())
/** What to do once going back is finished, which takes a moment. */
let afterBack: (() => void) | undefined
addEventListener('popstate', () => {
  const next = afterBack
  afterBack = undefined
  if (next) next()
  else if (closeTop(route.task !== null)) stay()
  else update()
})

/** Going back closed something on this page instead, so return to it. */
function stay() {
  const done = () => {}
  afterBack = done
  history.forward()
  // It was the button for forward after all, with nothing after it.
  setTimeout(() => {
    if (afterBack !== done) return
    afterBack = undefined
    update()
  }, 500)
}

export function go(path: string, replace = false, state: unknown = null) {
  if (afterBack) {
    afterBack = () => go(path, replace, state)
    return
  }
  history[replace ? 'replaceState' : 'pushState'](state, '', path)
  update()
}

export function openTask(id: string | null) {
  if (id) return go(`${route.path}?task=${id}`, route.task !== null, route.task === null ? 'task' : history.state)
  if (route.task === null) return
  if (history.state !== 'task') return go(route.path, true)
  // Opening it added a step, take that back.
  route.task = null
  afterBack = update
  history.back()
}

/** Handle clicks on links to other pages of the app. */
export function onLinkClick(event: MouseEvent) {
  if (event.defaultPrevented || event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  const link = (event.target as Element).closest?.('a')
  if (!link || link.target || link.origin !== location.origin || link.pathname.startsWith('/api/')) return
  event.preventDefault()
  go(link.pathname + link.search)
}
