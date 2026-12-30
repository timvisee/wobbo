// The export of Google Tasks: a file with all lists, from Google Takeout. There is
// an API as well, but that only works for apps that are registered at Google.

import { cut, fingerprint, newProject, newTask, openParents, quote, type Context, type ImportProject } from './importing'

type Item = Record<string, unknown>
const isItem = (value: unknown): value is Item => typeof value === 'object' && value !== null && !Array.isArray(value)
const text = (value: unknown) => (typeof value === 'string' ? value : '')
const listOf = (value: unknown) => (Array.isArray(value) ? value.filter(isItem) : [])
const moment = (value: unknown) => Date.parse(text(value)) || undefined

const isTask = (item: Item) => /^(needsAction|completed)$/.test(text(item.status))

/** All lists in a file, or nothing if it is something else. */
export function googleLists(data: unknown): Item[] | undefined {
  if (!isItem(data) || !Array.isArray(data.items)) return
  const items = listOf(data.items)
  if (data.kind === 'tasks#taskLists') return items
  // A single list, or without telling what it is.
  if (data.kind === 'tasks#tasks' || (items.length && 'title' in data && items.every(isTask))) return [data]
  if (items.length && items.every((item) => 'title' in item && Array.isArray(item.items) && listOf(item.items).every(isTask))) return items
}

export const readGoogle = (lists: Item[], context: Context): ImportProject[] =>
  lists.map((list) => {
    const project = newProject(context, text(list.title) || 'Google Tasks', `google:${text(list.id) || fingerprint(JSON.stringify(list))}`)
    const items = listOf(list.items).filter((item) => !item.deleted && (text(item.title).trim() || text(item.notes).trim()))
    const ids = new Set(items.map((item) => text(item.id)).filter(Boolean))
    const isBelow = (item: Item) => ids.has(text(item.parent)) && item.parent !== item.id
    const below = Map.groupBy(items.filter(isBelow), (item) => text(item.parent))
    const add = (item: Item, parent?: number) => {
      const index = project.tasks.push(readTask(item, project)) - 1
      project.tasks[index].parent = parent
      const children = below.get(text(item.id)) ?? []
      // Not twice, when tasks are part of each other.
      below.delete(text(item.id))
      // Google has one level, so anything deeper joins that.
      for (const child of children) add(child, parent ?? index)
    }
    for (const item of items) if (!isBelow(item)) add(item)
    openParents(project.tasks)
    return project
  })

function readTask(item: Item, project: ImportProject) {
  const [firstLine, ...rest] = text(item.notes).trim().split('\n')
  const title = text(item.title).trim()
  const notes = [title ? text(item.notes) : rest.join('\n')]
  for (const link of listOf(item.links)) {
    const address = text(link.link) || text(link.url)
    if (address) notes.push([text(link.description), address].filter(Boolean).join(': '))
  }
  // Midnight in UTC, which only means the day.
  const due_date = /^\d{4}-\d\d-\d\d/.exec(text(item.due))?.[0]
  const task = newTask(title || cut(firstLine, 2000), notes, { due_date, priority: item.starred === true ? 1 : 4, at: moment(item.created) })
  if (text(item.id)) task.source = text(item.id)
  if (item.status === 'completed') {
    const at = moment(item.completed)
    task.completed_at = at ?? Date.now()
    // Without a date it would count for today.
    if (!at) task.done = []
  } else if (Object.entries(item).some(([name, value]) => /recurrence/i.test(name) && value)) {
    project.problems.push(`${quote(task.task.content)} repeats, but not how often is known here. Set that again after importing`)
  }
  return task
}
