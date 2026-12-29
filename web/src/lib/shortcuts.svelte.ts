// Keys that do something by themselves. They can be turned off, as speech input types
// letters, and it is easy to hit one by accident.

import { remembered } from './store.svelte'

export const letterKeys = remembered<'on' | 'off'>('letter-keys', 'on')
export const lettersWork = () => letterKeys.value === 'on'

/** Whether this is such a key, and those are turned off. */
export const isOff = (event: KeyboardEvent) => !lettersWork() && event.key.length === 1 && !event.ctrlKey && !event.metaKey

/** Mentions the key for something, unless it does nothing. */
export const hint = (text: string, key: string) => (lettersWork() ? `${text} (${key})` : text)
