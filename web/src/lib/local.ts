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
}

// The browser can close the database at any time, such as when cleaning up. Open
// it again when needed after that.
let database: Promise<IDBDatabase> | undefined
const open = () =>
  (database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('wobbo', 1)
    request.onupgradeneeded = () => {
      request.result.createObjectStore('values')
      request.result.createObjectStore('changes', { keyPath: 'id', autoIncrement: true })
    }
    request.onsuccess = () => {
      request.result.onclose = () => (database = undefined)
      resolve(request.result)
    }
    request.onerror = () => reject(request.error)
  }))

/** Run a transaction, resolving to the result of a request once it is stored. */
async function transact<T>(
  mode: IDBTransactionMode,
  run: (values: IDBObjectStore, changes: IDBObjectStore) => IDBRequest<T> | void,
): Promise<T> {
  const db = await open()
  return new Promise((resolve, reject) => {
    const transaction = db.transaction(['values', 'changes'], mode)
    const request = run(transaction.objectStore('values'), transaction.objectStore('changes'))
    transaction.oncomplete = () => resolve(request?.result as T)
    transaction.onabort = () => reject(transaction.error)
  })
}

export const loadValue = <T>(key: string) => transact<T | undefined>('readonly', (values) => values.get(key))
export const saveValue = (key: string, value: unknown) =>
  transact('readwrite', (values) => values.put(value, key))

/** Remove the values whose key matches. */
export async function removeValues(matches: (key: string) => boolean) {
  const keys = await transact<IDBValidKey[]>('readonly', (values) => values.getAllKeys())
  const found = keys.map(String).filter(matches)
  if (found.length) await transact('readwrite', (values) => found.forEach((key) => void values.delete(key)))
}

export const loadData = () => loadValue<Data>('data')
export const saveData = (data: Data) => saveValue('data', data)

const NOTE = 'change:'

/** Changes that couldn't be stored, with the notes of them that may exist. */
let batches = 0
const unstored: { change: Change; note: string }[] = []

/** Store changes. They are kept in memory if that isn't possible. */
export async function addChanges(added: Change[]) {
  // Storing takes a moment, and is cancelled if the page closes meanwhile. Take
  // a note first, which is instant.
  const prefix = `${NOTE}${Date.now()}:${String(++batches).padStart(6, '0')}`
  const noted = added.map((change, i) => ({ change, note: `${prefix}:${String(i).padStart(6, '0')}:${Math.random()}` }))
  try {
    for (const { change, note } of noted) localStorage.setItem(note, JSON.stringify(change))
  } catch {
    // Full or blocked, so go without.
  }
  try {
    // Never overtake earlier ones.
    if (unstored.length) throw new Error()
    await transact('readwrite', (_, changes) => {
      for (const change of added) changes.add(change)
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
  await transact('readwrite', (_, changes) => {
    for (const note of notes) changes.add(JSON.parse(localStorage.getItem(note)!))
  })
  for (const note of notes) localStorage.removeItem(note)
}

export async function removeChange(change: Change) {
  if (change.id !== undefined) return void (await transact('readwrite', (_, changes) => changes.delete(change.id!)))
  const index = unstored.findIndex((item) => item.change === change)
  if (index >= 0) localStorage.removeItem(unstored.splice(index, 1)[0].note)
}

/** Changes by a user, oldest first. Fails when that can't be told for sure. */
export async function loadChanges(user: string): Promise<Change[]> {
  let stored: Change[] = []
  const usable = await open().then(() => true, () => false)
  if (usable) stored = await transact<Change[]>('readonly', (_, changes) => changes.getAll())
  return [...stored, ...unstored.map(({ change }) => change)].filter((change) => change.user === user)
}

/** Forget what the user could see, but keep changes that were not sent yet. */
export const clearData = () => transact('readwrite', (values) => values.clear())
