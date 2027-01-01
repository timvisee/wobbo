// The order of tasks in their list.
import type { Task } from './types'

type Ordered = Pick<Task, 'id' | 'project_id' | 'section_id' | 'parent_id' | 'position'>

/**
 * An order from the page, with the tasks that aren't on it put back after the one
 * they followed. Such as those that wait, which would end up last otherwise.
 */
export function withHidden(ids: string[], tasks: Ordered[], moved?: { task_id: string; section_id: string | null }): string[] {
  const shown = new Set(ids)
  const listed = tasks.filter((task) => shown.has(task.id) && task.id !== moved?.task_id)
  const [first] = listed
  if (!first) return ids
  const sections = new Set(listed.map(({ section_id }) => section_id))
  if (moved) sections.add(moved.section_id)
  const before = tasks
    .filter((task) => task.id !== moved?.task_id && task.project_id === first.project_id && task.parent_id === first.parent_id && sections.has(task.section_id))
    .sort((a, b) => a.position - b.position)
  const order = [...ids]
  before.forEach(({ id }, i) => {
    if (!shown.has(id)) order.splice(i ? order.indexOf(before[i - 1].id) + 1 : 0, 0, id)
  })
  return order
}
