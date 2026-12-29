// Tasks that were just added here, which light up for a moment.

import { SvelteSet } from 'svelte/reactivity'

const fresh = new SvelteSet<string>()

export const isFresh = (id: string) => fresh.has(id)

export function markFresh(ids: string[]) {
  // Not for an import, in which nobody looks for a single task.
  if (ids.length > 30) return
  for (const id of ids) fresh.add(id)
  setTimeout(() => ids.forEach((id) => fresh.delete(id)), 1700)
}
