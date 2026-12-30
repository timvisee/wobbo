// Comments that aren't sent yet, until the tab is closed. Kept apart for each
// person, as someone else may sign in on the same page.

import { store } from './store.svelte'

const PREFIX = 'draft '
const key = (taskId: string) => `${PREFIX}${store.user?.id} ${taskId}`

export const draftOf = (taskId: string) => sessionStorage.getItem(key(taskId)) ?? ''

/** Returns whether there is something new to keep. */
export function keepDraft(taskId: string, text: string): boolean {
  const isNew = !!text.trim() && text !== draftOf(taskId)
  try {
    if (text.trim()) sessionStorage.setItem(key(taskId), text)
    else sessionStorage.removeItem(key(taskId))
  } catch {
    // Without room for it, only this is lost.
  }
  return isNew
}

/** For when someone signs out. Also what this device remembers about templates and lists of others. */
export function forgetDrafts() {
  for (const name of Object.keys(localStorage)) if (name === 'template-origins' || name.startsWith('guest-view ')) localStorage.removeItem(name)
  for (const name of Object.keys(sessionStorage)) if (name.startsWith(PREFIX)) sessionStorage.removeItem(name)
}
