/** Remembers something small in the browser. Only for what it's fine to lose, as that can
 * be full or turned off, and the app has to go on then. Returns whether it worked. */
export function keep(key: string, value: string, storage: Storage = localStorage): boolean {
  try {
    storage.setItem(key, value)
    return true
  } catch {
    return false
  }
}
