// Completed tasks are not part of the state, so these are loaded when shown.

import { nameOf } from './prose'
import { gone } from './actions'
import { fold } from './fold'
import { store } from './store.svelte'
import { connection, load } from './sync.svelte'
import { showError } from './toasts.svelte'
import type { Task } from './types'

const PORTION = 200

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
      const query = new URLSearchParams({ limit: `${this.#limit}`, ...(current.projectId && { project_id: current.projectId }), ...(search && { search }) })
      let stale = false
      const timer = setTimeout(() => {
        load<Task[]>(`/tasks/completed?${query}`)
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
}
