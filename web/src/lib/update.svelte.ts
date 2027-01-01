// Moves a page that stays open for days, such as an installed app, along with
// upgrades of the server. By itself when nobody notices: nothing is typed or open, and
// people were away for a while. Otherwise it only says that there is a new version.

import { connection } from './sync.svelte'

const AWAY_MS = 30 * 60_000
const CHECK_MS = 15 * 60_000
/** After this, someone who came back is busy already. */
const PROMPT_MS = 1500

const SCRIPT = /<script type="module"[^>]* src="(\/assets\/[^"]+)"/

/** Whether the server has a newer version than this one. */
export const updates = $state({ available: false, dismissed: false })

let latestSeen = ''
let hiddenAt = 0
let checkedAt = Date.now()
/** The fields that someone typed in. */
const typed = new Set<HTMLInputElement>()
/** Increases when someone does something. */
let actions = 0

function hasText(): boolean {
  for (const field of typed) if (!field.isConnected) typed.delete(field)
  return [...typed].some((field) => field.value || field.isContentEditable)
}
const isBusy = () => !!document.querySelector('dialog[open], [popover]:popover-open:not([role=status])') || hasText()

/** What the server has now, if that is something else than what is open. */
async function newer(): Promise<string | undefined> {
  const current = document.querySelector('script[type=module][src^="/assets/"]')?.getAttribute('src')
  if (!current || !connection.online) return
  checkedAt = Date.now()
  // The service worker doesn't have this one, so it comes from the server.
  const page = await fetch('/index.html', { cache: 'no-store', signal: AbortSignal.timeout(10_000) }).then((response) => (response.ok ? response.text() : '')).catch(() => '')
  const latest = page.match(SCRIPT)?.[1]
  if (!latest) return
  updates.available = latest !== current
  // Say it again for one that is newer still.
  if (latest !== latestSeen) updates.dismissed = false
  latestSeen = latest
  return updates.available ? latest : undefined
}

/** Refresh when nobody notices. */
async function update() {
  if (connection.unsaved || isBusy()) return void newer()
  const before = actions
  const started = Date.now()
  const hidden = document.hidden
  const latest = await newer()
  if (!latest) return
  if (before !== actions || connection.unsaved || isBusy() || document.hidden !== hidden || (!hidden && Date.now() - started > PROMPT_MS)) return
  // With a poor connection the old one could open again. Don't keep trying.
  if (sessionStorage.getItem('updated') === latest) return
  sessionStorage.setItem('updated', latest)
  location.reload()
}

export function keepUpdated() {
  addEventListener('input', ({ target }) => {
    const field = target as HTMLInputElement
    if (field.matches('textarea, [contenteditable], input:not([type=checkbox], [type=radio], [type=range], [type=color])')) typed.add(field)
  }, true)
  for (const type of ['pointerdown', 'keydown']) addEventListener(type, () => actions++, true)
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) hiddenAt = Date.now()
    else if (hiddenAt && Date.now() - hiddenAt > AWAY_MS) update()
    else if (Date.now() - checkedAt > CHECK_MS) newer()
  })
  setInterval(() => (document.hidden && Date.now() - hiddenAt > AWAY_MS ? update() : newer()), CHECK_MS)
  // An upgrade restarts the server, so it's gone for a moment.
  let gone = false
  $effect.root(() => {
    $effect(() => {
      if (!connection.online) gone = true
      else if (gone) {
        gone = false
        newer()
      }
    })
  })
}
