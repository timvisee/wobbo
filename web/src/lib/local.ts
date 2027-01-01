// Storage in the browser: a copy of the state, and the changes that still have
// to be sent to the server. This is what makes the app work offline.

import type { Data } from './types'

export interface Change {
  id?: number
  user: string
  method: string
  path: string
  body?: unknown
  /** What was changed, to mention when the server refuses it. */
  name?: string
  /** When it was changed. */
  at?: number
  /** Not to be sent before this moment, as it can still be undone. */
  after?: number
  /** The note that was taken of it, to never store it twice. */
  note?: string
}

/** Some browsers never answer at times, which must not keep the app from opening. */
const OPEN_MS = 5000

// The browser can close the database at any time, such as when cleaning up or
// after sleeping. Open it again when needed after that.
let database: Promise<IDBDatabase> | undefined
/** How many more times to expect that it works, as there may be something in it. */
let hope = 0
const open = () => {
  if (database) return database
  const opening = new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('wobbo', 1)
    setTimeout(() => reject(new Error('The storage of the browser does not respond')), OPEN_MS)
    request.onupgradeneeded = () => {
      request.result.createObjectStore('values')
      request.result.createObjectStore('changes', { keyPath: 'id', autoIncrement: true })
    }
    request.onsuccess = () => {
      hope = 3
      request.result.onclose = forget
      // Don't get in the way of removing it.
      request.result.onversionchange = () => {
        request.result.close()
        forget()
      }
      resolve(request.result)
    }
    request.onerror = () => reject(request.error)
  })
  const forget = () => {
    if (database === opening) database = undefined
  }
  opening.catch(forget)
  return (database = opening)
}

/** Run a transaction, resolving to the result of a request once it is stored. */
async function transact<T>(
  mode: IDBTransactionMode,
  run: (values: IDBObjectStore, changes: IDBObjectStore) => IDBRequest<T> | void,
  again = true,
): Promise<T> {
  const db = await open()
  try {
    return await new Promise((resolve, reject) => {
      const transaction = db.transaction(['values', 'changes'], mode)
      transaction.oncomplete = () => resolve(request?.result as T)
      transaction.onabort = () => reject(transaction.error)
      let request: IDBRequest<T> | void
      try {
        request = run(transaction.objectStore('values'), transaction.objectStore('changes'))
      } catch (error) {
        // All or nothing.
        transaction.abort()
        reject(error)
      }
    })
  } catch (error) {
    // The connection was lost without telling us. Nothing was stored in that case.
    if (!again || !['InvalidStateError', 'UnknownError'].includes((error as Error | null)?.name ?? '')) throw error
    db.close()
    database = undefined
    return transact(mode, run, false)
  }
}

export const loadValue = <T>(key: string) => transact<T | undefined>('readonly', (values) => values.get(key))
/** Store it without waiting for anything else, so that this also works while the page closes. */
const finish = ({ transaction }: IDBObjectStore) => transaction.commit?.()

/** While signing out, nothing that still arrives may be stored again. */
let clearing = false
export const keepAgain = () => void (clearing = false)

export const saveValue = async (key: string, value: unknown) => {
  if (clearing) return
  await transact('readwrite', (values) => {
    values.put(value, key)
    finish(values)
  })
}

/** Remove the values whose key matches. */
export async function removeValues(matches: (key: string) => boolean) {
  const keys = await transact<IDBValidKey[]>('readonly', (values) => values.getAllKeys())
  const found = keys.map(String).filter(matches)
  if (found.length) await transact('readwrite', (values) => found.forEach((key) => void values.delete(key)))
}

/** With the tag that the server gave it, if nothing was changed here since. */
export type Stored = Data & { tag?: string }
export const loadData = () => loadValue<Stored>('data')
/** Whether this can be shown, as nothing would work with a broken copy. */
export const isUsable = (data: Data | undefined): data is Data =>
  !!data?.user?.id && [data.projects, data.sections, data.tasks, data.labels].every((list) => Array.isArray(list) && list.every((item) => item && typeof item === 'object')) &&
  data.projects.some((project) => project.is_inbox) && !!data.members && data.tasks.every((task) => typeof task.content === 'string' && Array.isArray(task.labels))
/** Also remembers when, to tell which changes it doesn't include yet. */
export const saveData = async (data: Stored) => {
  if (clearing) return
  await transact('readwrite', (values) => {
    values.put(data, 'data')
    values.put(Date.now(), 'saved')
    finish(values)
  })
}

const NOTE = 'change:'

/** Changes that couldn't be stored, with the notes of them that may exist. */
let batches = 0
const unstored: { change: Change; note: string }[] = []

/** Store changes. They are kept in memory if that isn't possible. */
export async function addChanges(added: Change[]) {
  // Storing takes a moment, and is cancelled if the page closes meanwhile. Take
  // a note first, which is instant.
  const prefix = `${NOTE}${Date.now()}:${String(++batches).padStart(6, '0')}`
  const noted = added.map((change, i) => {
    const note = `${prefix}:${String(i).padStart(6, '0')}:${Math.random()}`
    return { change: { ...change, note }, note }
  })
  try {
    for (const { change, note } of noted) localStorage.setItem(note, JSON.stringify(change))
  } catch {
    // Full or blocked, so go without.
  }
  try {
    // Never overtake earlier ones.
    if (unstored.length) throw new Error()
    await transact('readwrite', (_, changes) => {
      for (const { change } of noted) changes.add(change)
      finish(changes)
    })
  } catch {
    unstored.push(...noted)
    return
  }
  for (const { note } of noted) localStorage.removeItem(note)
}

/** Store changes that were only noted when the page closed. */
export async function recoverChanges() {
  const notes = Object.keys(localStorage)
    .filter((key) => key.startsWith(NOTE) && !unstored.some(({ note }) => note === key))
    .sort()
  if (!notes.length) return
  const store = transact('readwrite', (_, changes) => {
    // The page may have closed right after storing them, or another tab is doing
    // that right now.
    const stored = changes.getAll()
    stored.onsuccess = () => {
      const known = new Set((stored.result as Change[]).map(({ note }) => note))
      for (const note of notes) {
        const change = known.has(note) ? undefined : read(note)
        if (change) changes.add({ ...change, note })
      }
    }
  })
  try {
    await store
  } catch {
    // Send them from here.
    for (const note of notes) {
      const change = read(note)
      if (change) unstored.push({ change, note })
    }
    return
  }
  for (const note of notes) localStorage.removeItem(note)
}

/** Nothing when it was removed, or is broken. That must not keep the others from being found. */
function read(note: string): Change | undefined {
  try {
    const change = JSON.parse(localStorage.getItem(note) ?? 'null')
    return change?.user && change.method && change.path ? change : undefined
  } catch {
    return undefined
  }
}

/** Whether changes would be lost if the page closes now. */
export function atRisk(): boolean {
  try {
    return unstored.some(({ note }) => localStorage.getItem(note) === null)
  } catch {
    return unstored.length > 0
  }
}

/** Changes that are done, but could not be removed. */
const done = new Set<number>()

export async function removeChange(change: Change) {
  if (change.id !== undefined) {
    done.add(change.id)
    // Never send it again, but don't hold up the rest either.
    await transact('readwrite', (_, changes) => changes.delete(change.id!)).then(() => done.delete(change.id!), () => {})
    return
  }
  const index = unstored.findIndex((item) => item.change === change)
  if (index >= 0) localStorage.removeItem(unstored.splice(index, 1)[0].note)
}

/** Changes by a user, oldest first. Fails when that can't be told for sure. */
export async function loadChanges(user: string): Promise<Change[]> {
  let stored: Change[] = []
  const usable = await open().then(() => true, () => false)
  // There is none in a private window of some browsers, which is different from one that broke.
  if (!usable && hope-- > 0) throw new Error('The storage of the browser broke')
  if (usable) stored = await transact<Change[]>('readonly', (_, changes) => changes.getAll())
  // Another tab may have stored what we couldn't.
  const known = new Set(stored.map(({ note }) => note))
  return [...stored, ...unstored.filter(({ note }) => !known.has(note)).map(({ change }) => change)].filter((change) => change.user === user && !done.has(change.id!))
}

/** How many changes wait on this device, whoever made them. */
export async function countChanges(): Promise<number> {
  const stored = await transact<number>('readonly', (_, changes) => changes.count()).catch(() => 0)
  return stored + unstored.length
}

/** Forget what the user could see, but keep changes that were not sent yet. */
export function clearData() {
  clearing = true
  return transact('readwrite', (values) => values.clear())
}
