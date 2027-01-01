// A task that was being typed when what it was typed in went away. Offered to continue with.
import type { Defaults } from '../ui/TaskEditor.svelte'

let show: (draft: Defaults) => void = () => {}
/** The app shows the offer. */
export const onUnfinished = (action: typeof show) => (show = action)
export const offerUnfinished = (draft: Defaults) => show(draft)

const KEY = 'unfinished'

/** For when the page is loaded again, or closed and opened again by the browser. */
export function storeUnfinished(user: string, draft: Defaults) {
  try {
    sessionStorage.setItem(KEY, JSON.stringify({ user, draft }))
  } catch { /* It's lost then, as it would be without this. */ }
}
export function dropUnfinished() {
  try {
    sessionStorage.removeItem(KEY)
  } catch { /* Nothing was stored either. */ }
}
/** Only for who typed it. Stays until something is done with it. */
export function findUnfinished(user: string): Defaults | undefined {
  try {
    const stored = JSON.parse(sessionStorage.getItem(KEY) ?? 'null')
    if (stored?.user === user) return stored.draft
  } catch { /* Then there is nothing. */ }
  dropUnfinished()
}
