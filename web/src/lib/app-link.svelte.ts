// Opening pages in the Android app. Browsers don't tell whether it is there, so
// this remembers it from signing in to the app, which goes through here.

import { keep } from './keep'
import { appLink } from './app-link'
import { route } from './router.svelte'
import { remembered, store } from './store.svelte'
import { toast } from './toasts.svelte'

export const onAndroid = /Android/.test(navigator.userAgent)

/** Whether the app is on this device, as far as we know. */
const known = remembered<'yes' | 'no'>('app', 'no')
/** What someone wants on this device. */
const choice = remembered<'ask' | 'always' | 'never'>('app-open', 'ask')
/** How it went: how many times it opened, or failed to in a row. */
const opened = remembered<string>('app-opened', '0')
const failed = remembered<string>('app-failed', '0')

/** The app opened this page itself, so don't send people back. Lasts as long as the tab. */
const STAY = 'app-stay'
const visit = $state({ stay: sessionStorage.getItem(STAY) !== null })
function stay() {
  visit.stay = true
  keep(STAY, '', sessionStorage)
}
const query = new URLSearchParams(location.search)
/** Who it was opened for, which can be someone else than is signed in to this browser. */
export const openedFor = query.get('from') === 'app' ? query.get('user') : null
if (query.get('from') === 'app') {
  stay()
  query.delete('from')
  query.delete('user')
  history.replaceState(history.state, '', location.pathname + (query.size ? `?${query}` : ''))
}

/** Someone just signed in to it from here. */
export function foundApp() {
  known.value = 'yes'
  failed.value = '0'
  stay()
}

export const appChoice = {
  /** Choosing also means that it's there, such as for someone who signed in with another browser. */
  get value() {
    return known.value === 'yes' ? choice.value : 'never'
  },
  set value(next: 'ask' | 'always' | 'never') {
    choice.value = next
    if (next === 'never') return
    known.value = 'yes'
    failed.value = '0'
    visit.stay = false
    sessionStorage.removeItem(STAY)
  },
}

const link = () => (store.user ? appLink(location.origin, route.path, route.task, store.user.id) : undefined)
// The website as an app of its own is a choice too.
const installed = matchMedia('(display-mode: standalone)').matches

export const appBar = {
  get shown() {
    return onAndroid && !installed && appChoice.value !== 'never' && !visit.stay && !!link()
  },
  /** Once it worked, so that people know what they choose. */
  get offersAlways() {
    return choice.value !== 'always' && Number(opened.value) > 0
  },
}

/** How long opening an app normally takes at most, and on a slow device or when the browser asks first. */
const OPEN_MS = 2500
const LATE_MS = 20_000

/** Resolves to whether something else came on top of this page. */
const leaves = (ms: number) =>
  new Promise<boolean>((resolve) => {
    const check = () => document.hidden && done(true)
    const done = (left: boolean) => {
      document.removeEventListener('visibilitychange', check)
      clearTimeout(timer)
      resolve(left)
    }
    const timer = setTimeout(() => done(false), ms)
    document.addEventListener('visibilitychange', check)
  })

async function launch(address: string): Promise<boolean> {
  const left = leaves(OPEN_MS)
  location.href = address
  const worked = () => {
    known.value = 'yes'
    opened.value = String(Number(opened.value) + 1)
    failed.value = '0'
  }
  if (await left) {
    worked()
    return true
  }
  leaves(LATE_MS).then((late) => late && worked())
  return false
}

/** From a click, which browsers want for this. */
export async function openInApp() {
  const address = link()
  if (!address || (await launch(address))) return
  // The browser may have asked first, so once doesn't say much.
  failed.value = String(Number(failed.value) + 1)
  if (Number(failed.value) > 1) known.value = 'no'
  toast(known.value === 'yes' ? 'The app didn’t open. Is it still on this device?' : 'The app didn’t open, so this won’t ask again. You can change that in the settings.')
}

let tried = false
/** Continue in the app, for who chose that. Not when reloading or going back. Browsers may refuse, and then the bar is still there. */
export function openByItself() {
  if (tried) return
  tried = true
  const [start] = performance.getEntriesByType('navigation') as PerformanceNavigationTiming[]
  if (!appBar.shown || choice.value !== 'always' || (start && start.type !== 'navigate')) return
  void launch(link()!)
}
