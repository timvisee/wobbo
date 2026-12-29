// Moves a page that stays open for days, such as an installed app, along with
// upgrades of the server. Only when nobody notices: nothing is typed or open, and
// people were away for a while.

import { connection } from './sync.svelte'

const AWAY_MS = 30 * 60_000
const CHECK_MS = 60 * 60_000
/** After this, someone who came back is busy already. */
const PROMPT_MS = 1500

const SCRIPT = /<script type="module"[^>]* src="(\/assets\/[^"]+)"/

let hiddenAt = 0
/** The last field that someone typed in. */
let typed: HTMLInputElement | undefined
/** Increases when someone does something. */
let actions = 0

const isBusy = () => !!document.querySelector('dialog[open], [popover]:popover-open:not([role=status])') || !!(typed?.isConnected && (typed.value || typed.isContentEditable))

async function update() {
  const current = document.querySelector('script[type=module][src^="/assets/"]')?.getAttribute('src')
  if (!current || !connection.online || connection.unsaved || isBusy()) return
  const before = actions
  const started = Date.now()
  const hidden = document.hidden
  // The service worker doesn't have this one, so it comes from the server.
  const page = await fetch('/index.html', { cache: 'no-store', signal: AbortSignal.timeout(10_000) }).then((response) => (response.ok ? response.text() : ''), () => '')
  const latest = page.match(SCRIPT)?.[1]
  if (!latest || latest === current) return
  if (before !== actions || connection.unsaved || isBusy() || document.hidden !== hidden || (!hidden && Date.now() - started > PROMPT_MS)) return
  // With a poor connection the old one could open again. Don't keep trying.
  if (sessionStorage.getItem('updated') === latest) return
  sessionStorage.setItem('updated', latest)
  location.reload()
}

export function keepUpdated() {
  addEventListener('input', ({ target }) => {
    const field = target as HTMLInputElement
    if (field.matches('textarea, [contenteditable], input:not([type=checkbox], [type=radio], [type=range], [type=color])')) typed = field
  }, true)
  for (const type of ['pointerdown', 'keydown']) addEventListener(type, () => actions++, true)
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) hiddenAt = Date.now()
    else if (hiddenAt && Date.now() - hiddenAt > AWAY_MS) update()
  })
  setInterval(() => document.hidden && Date.now() - hiddenAt > AWAY_MS && update(), CHECK_MS)
}
