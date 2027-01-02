// Completed tasks are not part of the state, so these are loaded when shown.

import { nameOf } from './prose'
import { gone } from './actions'
import { fold } from './fold'
import { loadChanges } from './local'
import { completedBy } from './stats'
import { store } from './store.svelte'
import { connection, load } from './sync.svelte'
import { showError } from './toasts.svelte'
import type { Task } from './types'

const PORTION = 200

/** What the server counted, with what it has yet to hear about. Use while creating a component. */
export function countsWaiting<T extends { at: number; project_id?: string | null }>(counted: () => T[]) {
  let waiting = $state.raw<T[]>([])
  $effect(() => {
    const user = store.user?.id
    if (connection.online || !connection.waiting || !user) return void (waiting = [])
    let stale = false
    void loadChanges(user).then((changes) => {
      if (!stale) waiting = completedBy(changes).map(({ id, at }) => ({ at, project_id: store.tasks.find((task) => task.id === id)?.project_id ?? null }) as T)
    }, () => {})
    return () => (stale = true)
  })
  return { get all() { return waiting.length ? [...counted(), ...waiting] : counted() } }
}

/** The same as the server does, see `completed` in `src/tasks.rs`. */
const wordsOf = (search: string) => fold(search).split(/\s+/).filter(Boolean)
const hasAll = (text: string, words: string[]) => !words.length || words.every((word) => fold(text).includes(word))

/** Keeps up with changes. Loads nothing while the filter is `null`. Use while creating a component. */
export class CompletedTasks {
  #filter: () => { projectId?: string; search?: string } | null
  #loaded = $state.raw<Task[]>()
  #limit = $state(PORTION)
  #answered = $state('')
  /** Not available, as there is no connection. */
  missing = $state(false)

  // What was completed on this device may not have reached the server yet.
  #local = $derived(new Set(store.tasks.map(({ id }) => id)))
  /** The latest first, or nothing until they are loaded. */
  tasks = $derived.by(() => {
    const filter = this.#filter()
    if (!filter || !this.#loaded) return
    const { projectId, search = '' } = filter
    const words = wordsOf(search)
    return [...store.tasks, ...this.#loaded.filter(({ id }) => !this.#local.has(id))]
      .filter((task) => task.completed_at && (!projectId || task.project_id === projectId) && !gone.has(task.id) && hasAll(`${nameOf(task)}\n${task.description}`, words))
      .sort((a, b) => b.completed_at! - a.completed_at!)
  })
  /** The server didn't answer this search yet. */
  searching = $derived.by(() => !this.missing && (this.#filter()?.search?.trim() ?? '') !== this.#answered)
  hasMore = $derived.by(() => !!this.#loaded && this.#loaded.length >= this.#limit)

  constructor(filter: () => { projectId?: string; search?: string } | null) {
    this.#filter = filter
    $effect(() => {
      // Load again whenever anything changes, or a bit after typing.
      void store.tasks
      void connection.loads
      const current = filter()
      if (!current) return
      const search = current.search?.trim()
      const path = this.#path(this.#limit)
      let stale = false
      const timer = setTimeout(() => {
        load<Task[]>(path)
          .then((result) => {
            if (stale) return
            if (result) this.#loaded = result
            this.#answered = search ?? ''
            this.missing = !result
          })
          .catch((error) => {
            if (stale) return
            this.missing = !this.#loaded
            this.#answered = search ?? ''
            showError(error)
          })
      }, search ? 250 : 0)
      return () => {
        stale = true
        clearTimeout(timer)
      }
    })
  }

  more = () => void (this.#limit += PORTION)

  #path(limit: number) {
    const { projectId, search } = this.#filter() ?? {}
    return `/tasks/completed?${new URLSearchParams({ limit: `${limit}`, ...(projectId && { project_id: projectId }), ...(search?.trim() && { search: search.trim() }) })}`
  }
  /** Up to this many, also those that aren't shown yet. Only the ones that are known here without a connection. */
  async all(most: number): Promise<Task[]> {
    const shown = $state.snapshot(this.tasks ?? []) as Task[]
    const found = await load<Task[]>(this.#path(most)).catch(() => undefined)
    const known = new Set(shown.map(({ id }) => id))
    return [...shown, ...(found ?? []).filter(({ id }) => !known.has(id) && !gone.has(id) && !this.#local.has(id))].slice(0, most)
  }
}
