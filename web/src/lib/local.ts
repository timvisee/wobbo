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
}

const opened = new Promise<IDBDatabase>((resolve, reject) => {
  const request = indexedDB.open('wobbo', 1)
  request.onupgradeneeded = () => {
    request.result.createObjectStore('values')
    request.result.createObjectStore('changes', { keyPath: 'id', autoIncrement: true })
  }
  request.onsuccess = () => resolve(request.result)
  request.onerror = () => reject(request.error)
})
opened.catch(() => {})

/** Run a transaction, resolving to the result of a request once it is stored. */
async function transact<T>(
  mode: IDBTransactionMode,
  run: (values: IDBObjectStore, changes: IDBObjectStore) => IDBRequest<T> | void,
): Promise<T> {
  const db = await opened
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

export const loadData = () => loadValue<Data>('data')
export const saveData = (data: Data) => saveValue('data', data)

const NOTE = 'change:'

/** Store changes along with the state they result in. */
export async function addChanges(added: Change[], data: Data) {
  // Storing takes a moment, and is cancelled if the page closes meanwhile. Take
  // a note first, which is instant.
  const now = Date.now()
  const notes = added.map((_, i) => `${NOTE}${now}:${String(i).padStart(6, '0')}:${Math.random()}`)
  try {
    notes.forEach((note, i) => localStorage.setItem(note, JSON.stringify(added[i])))
  } catch {
    // Full or blocked, so go without.
  }
  try {
    await transact('readwrite', (values, changes) => {
      values.put(data, 'data')
      for (const change of added) changes.add(change)
    })
  } finally {
    for (const note of notes) localStorage.removeItem(note)
  }
}

/** Store changes that were only noted when the page closed. */
export async function recoverChanges() {
  const notes = Object.keys(localStorage).filter((key) => key.startsWith(NOTE)).sort()
  if (!notes.length) return
  await transact('readwrite', (_, changes) => {
    for (const note of notes) changes.add(JSON.parse(localStorage.getItem(note)!))
  })
  for (const note of notes) localStorage.removeItem(note)
}

export const removeChange = (id: number) => transact('readwrite', (_, changes) => changes.delete(id))

/** Changes by a user, oldest first. */
export async function loadChanges(user: string): Promise<Change[]> {
  const all = await transact<Change[]>('readonly', (_, changes) => changes.getAll())
  return all.filter((change) => change.user === user)
}

/** Forget what the user could see, but keep changes that were not sent yet. */
export const clearData = () => transact('readwrite', (values) => values.clear())
