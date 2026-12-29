// Completed tasks are not part of the state, so these are loaded when shown.

import { gone } from './actions'
import { store } from './store.svelte'
import { connection, load } from './sync.svelte'
import { showError } from './toasts.svelte'
import type { Task } from './types'

const PORTION = 200

/** Keeps up with changes. Loads nothing while the filter is `null`. Use while creating a component. */
export class CompletedTasks {
  #filter: () => { projectId?: string; search?: string } | null
  #loaded = $state.raw<Task[]>()
  #limit = $state(PORTION)
  /** Not available, as there is no connection. */
  missing = $state(false)

  // What was completed on this device may not have reached the server yet.
  #local = $derived(new Set(store.tasks.map(({ id }) => id)))
  /** The latest first, or nothing until they are loaded. */
  tasks = $derived.by(() => {
    const filter = this.#filter()
    if (!filter || !this.#loaded) return
    const { projectId, search = '' } = filter
    const text = search.trim().toLowerCase()
    return [...store.tasks, ...this.#loaded.filter(({ id }) => !this.#local.has(id))]
      .filter((task) => task.completed_at && (!projectId || task.project_id === projectId) && !gone.has(task.id) && task.content.toLowerCase().includes(text))
      .sort((a, b) => b.completed_at! - a.completed_at!)
  })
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
            this.missing = !result
          })
          .catch((error) => {
            if (stale) return
            this.missing = !this.#loaded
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
