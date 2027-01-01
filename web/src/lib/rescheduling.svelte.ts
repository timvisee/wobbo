// Giving several tasks another date. What is picked is only applied afterwards, as it can
// take a few steps, which should be undone at once.
import { updateTasks } from './actions'
import { schedule, task as findTask } from './store.svelte'
import type { Schedule, Task } from './types'

type Change = (current: Schedule) => Schedule

export class Rescheduling {
  /** What was picked so far. */
  value = $state.raw<Schedule>()
  // State has its old value again while a component goes away.
  #changes: Change[] = []
  #ids: string[] = []

  pick(tasks: Task[], from: Schedule, change: Change) {
    this.#ids = tasks.map(({ id }) => id)
    this.#changes.push(change)
    this.value = change(this.value ?? from)
  }
  apply = () => {
    const [ids, changes] = [this.#ids, this.#changes]
    this.#changes = []
    this.#ids = []
    this.value = undefined
    if (!changes.length) return
    const tasks = ids.flatMap((id) => findTask(id) ?? [])
    updateTasks(tasks, (task) => changes.reduce((current, change) => change(current), schedule(task)), 'rescheduled')
  }
}
