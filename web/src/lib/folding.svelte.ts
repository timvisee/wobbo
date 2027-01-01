// What someone folded or unfolded, which this device remembers. Everything else
// follows the settings.

import { keep } from './keep'

/** The last ones are enough, as tasks come and go. */
const MOST = 500

function folding(key: string) {
  const read = (text: string | null): [string, boolean][] => {
    try {
      const all: unknown = JSON.parse(text ?? '[]')
      return Array.isArray(all) ? all.filter((each) => Array.isArray(each) && typeof each[0] === 'string') : []
    } catch {
      return []
    }
  }
  let stored: string | null = null
  try {
    stored = localStorage.getItem(key)
  } catch {
    // Some browsers don't allow it.
  }
  let chosen = $state.raw(new Map(read(stored)))
  // Another tab changed it.
  addEventListener('storage', (event) => { if (event.key === key) chosen = new Map(read(event.newValue)) })
  const save = (all: [string, boolean][]) => {
    chosen = new Map(all.slice(-MOST))
    keep(key, JSON.stringify([...chosen]))
  }
  return {
    /** Whether it's folded, or nothing if the user didn't choose. */
    get: (id: string) => chosen.get(id),
    set: (id: string, folded: boolean) => save([...[...chosen].filter(([other]) => other !== id), [id, folded]]),
    /** When something else becomes usual. */
    forget: () => save([]),
  }
}

export const foldedTasks = folding('folded-tasks')
export const foldedSections = folding('folded-sections')

// These used to be kept for each project, and only the folded ones.
try {
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith('folded:')) continue
    for (const id of localStorage.getItem(key)!.match(/[\da-f]{8}-[\da-f-]{27}/g) ?? []) foldedSections.set(id, true)
    localStorage.removeItem(key)
  }
} catch {
  // As above.
}
