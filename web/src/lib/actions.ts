// Everything the user can change, also while offline. Each of these predicts what
// the server is going to do. The state is loaded again after, so a prediction
// only has to be right enough until then.

import { formatDate } from './dates'
import { nextOccurrence } from './recurrence'
import { inbox, membersOf, person, sectionsOf, store, subtasksOf, task as findTask } from './store.svelte'
import { change } from './sync.svelte'
import { toast } from './toasts.svelte'
import type { Project, Section, Task } from './types'

/** A UUIDv7. Browsers only offer `crypto.randomUUID` on HTTPS. */
export function newId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  let time = Date.now()
  for (let i = 5; i >= 0; i--) {
    bytes[i] = time % 256
    time = Math.floor(time / 256)
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x70
  bytes[8] = (bytes[8] & 0x3f) | 0x80
  const hex = [...bytes].map((byte) => byte.toString(16).padStart(2, '0')).join('')
  return hex.replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-')
}

const last = (items: { position: number }[]) => Math.max(0, ...items.map(({ position }) => position)) + 1

// Tasks.

export type TaskInput = Partial<
  Omit<Task, 'id' | 'created_by' | 'position' | 'completed_at' | 'created_at' | 'comment_count'>
>

export function addTask(input: TaskInput & { content: string }): Task {
  const at = Date.now()
  const id = newId()
  const parent = findTask(input.parent_id ?? null)
  const task: Task = {
    description: '',
    priority: 4,
    due_date: null,
    due_time: null,
    recurrence: null,
    assignee_id: null,
    labels: [],
    section_id: null,
    parent_id: null,
    project_id: inbox().id,
    ...input,
    ...(parent && { project_id: parent.project_id, section_id: parent.section_id }),
    id,
    created_by: store.user!.id,
    position: 0,
    completed_at: null,
    created_at: at,
    comment_count: 0,
  }
  task.position = last(store.tasks.filter(({ project_id }) => project_id === task.project_id))
  change('POST', '/tasks', { ...input, id, at }, () => store.tasks.push(task), input.content)
  return task
}

function applyInput(task: Task, input: TaskInput) {
  Object.assign(task, input)
  if (!task.due_date) task.due_time = task.recurrence = null
  if (input.project_id || input.section_id !== undefined) {
    for (const child of subtasksOf(task.id)) {
      child.project_id = task.project_id
      child.section_id = task.section_id
    }
    if (task.parent_id && !input.parent_id) task.parent_id = null
    if (task.assignee_id && !person(task.project_id, task.assignee_id)) task.assignee_id = null
  }
}

export function updateTask({ id, content }: Task, input: TaskInput) {
  change('PATCH', `/tasks/${id}`, input, () => {
    const task = findTask(id)
    if (task) applyInput(task, input)
  }, content)
}

export function deleteTask({ id, content }: Task) {
  const deleted = store.tasks.filter((task) => task.id === id || task.parent_id === id)
  change('DELETE', `/tasks/${id}`, undefined, () => {
    store.tasks = store.tasks.filter((task) => task.id !== id && task.parent_id !== id)
  })
  const undo = () =>
    change('POST', `/tasks/${id}/restore`, undefined, () => {
      store.tasks.push(...deleted.filter((task) => !findTask(task.id)))
    }, content)
  toast('Task deleted', { undo })
}

export function completeTask(task: Task) {
  const { id, content, due_date, recurrence } = task
  const { today } = store
  const at = Date.now()
  const next = recurrence && due_date ? nextOccurrence(recurrence, due_date, today) : null
  change('POST', `/tasks/${id}/complete`, { today, due_date, at }, () => {
    const local = findTask(id)
    if (local && next) {
      local.due_date = next
      for (const child of subtasksOf(id)) child.completed_at = null
    } else {
      for (const item of [local, ...subtasksOf(id)]) if (item) item.completed_at ??= at
    }
  }, content)
  if (next) {
    toast(`Done, next up ${formatDate(next, today)}`, { undo: () => undoOccurrence(task) })
  } else {
    toast('Task completed', { undo: () => reopenTask({ ...task, completed_at: at }) })
  }
}

/** Take back completing an occurrence of a recurring task. */
function undoOccurrence({ id, content, due_date }: Task) {
  change('POST', `/tasks/${id}/reopen?due_date=${due_date}`, undefined, () => {
    const task = findTask(id)
    if (task) task.due_date = due_date
  }, content)
}

export function reopenTask(task: Task) {
  const { id, content, completed_at } = task
  change('POST', `/tasks/${id}/reopen`, undefined, () => {
    if (!findTask(id)) store.tasks.push({ ...task })
    for (const item of store.tasks) {
      const along = item.parent_id === id && item.completed_at === completed_at
      if (item.id === id || item.id === task.parent_id || along) item.completed_at = null
    }
  }, content)
}

/** Order tasks, moving one of them to another section or project if needed. */
export function reorderTasks(ids: string[], moved?: { task_id: string; project_id: string; section_id: string | null }) {
  const from = moved && findTask(moved.task_id)
  const stays = from && from.project_id === moved.project_id && from.section_id === moved.section_id
  const target = stays ? undefined : moved
  change('POST', '/tasks/reorder', { ids, target }, () => {
    if (target && from) applyInput(from, { project_id: target.project_id, section_id: target.section_id })
    ids.forEach((id, position) => {
      const task = findTask(id)
      if (task) task.position = position
    })
  })
}

export function addComment(task: Task, content: string) {
  const id = newId()
  const at = Date.now()
  change('POST', `/tasks/${task.id}/comments`, { id, at, content }, () => {
    const { id: user_id, name: user_name } = store.user!
    const comment = { id, user_id, user_name, content, created_at: at }
    store.comments[task.id] = [...(store.comments[task.id] ?? []), comment]
    const local = findTask(task.id)
    if (local) local.comment_count++
  }, content)
}

export function deleteComment(task: Task, id: string) {
  change('DELETE', `/comments/${id}`, undefined, () => {
    store.comments[task.id] = (store.comments[task.id] ?? []).filter((comment) => comment.id !== id)
    const local = findTask(task.id)
    if (local) local.comment_count--
  })
}

// Projects.

export function addProject(input: Pick<Project, 'name' | 'color' | 'layout'>): string {
  const id = newId()
  const { id: owner_id, name, email } = store.user!
  change('POST', '/projects', { ...input, id }, () => {
    const position = last(store.projects)
    store.projects.push({ ...input, id, owner_id, position, is_inbox: false, archived: false, favorite: false })
    store.members[id] = [{ id: owner_id, name, email }]
  }, input.name)
  return id
}

export const updateProject = (project: Project, input: Partial<Project>) =>
  change('PATCH', `/projects/${project.id}`, input, () => Object.assign(project, input), project.name)

function forgetProject(id: string) {
  store.projects = store.projects.filter((project) => project.id !== id)
  store.sections = store.sections.filter((section) => section.project_id !== id)
  store.tasks = store.tasks.filter((task) => task.project_id !== id)
}

export const deleteProject = ({ id }: Project) =>
  change('DELETE', `/projects/${id}`, undefined, () => forgetProject(id))

export function reorderProjects(projects: Project[]) {
  const ids = projects.map(({ id }) => id)
  change('POST', '/projects/reorder', { ids }, () => {
    store.projects = [...store.projects.filter(({ id }) => !ids.includes(id)), ...projects]
  })
}

/** Remove someone from a project, or leave it. */
export const removeMember = ({ id }: Project, memberId: string) =>
  change('DELETE', `/projects/${id}/members/${memberId}`, undefined, () => {
    if (memberId === store.user!.id) return forgetProject(id)
    store.members[id] = membersOf(id).filter((member) => member.id !== memberId)
    for (const task of store.tasks) {
      if (task.project_id === id && task.assignee_id === memberId) task.assignee_id = null
    }
  })

export function addSection({ id: project_id }: Project, name: string) {
  const id = newId()
  change('POST', `/projects/${project_id}/sections`, { id, name }, () => {
    store.sections.push({ id, project_id, name, position: last(sectionsOf(project_id)) })
  }, name)
}

export const renameSection = (section: Section, name: string) =>
  change('PATCH', `/sections/${section.id}`, { name }, () => (section.name = name), name)

export const reorderSections = ({ id }: Project, ids: string[]) =>
  change('POST', `/projects/${id}/sections/reorder`, { ids }, () => {
    for (const section of sectionsOf(id)) section.position = ids.indexOf(section.id)
  })

export const deleteSection = ({ id }: Section) =>
  change('DELETE', `/sections/${id}`, undefined, () => {
    store.sections = store.sections.filter((section) => section.id !== id)
    store.tasks = store.tasks.filter((task) => task.section_id !== id)
  })
