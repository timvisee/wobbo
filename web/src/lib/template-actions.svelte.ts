// Saving and using templates. Like other changes, these work offline.

import { nameOf } from './prose'
import { keep } from './keep'
import { last, newId, newTask } from './actions'
import { askFirst, quoted } from './question.svelte'
import { go } from './router.svelte'
import { allSectionsOf, drafts, isShared, membersOf, project as findProject, sectionsOf, store } from './store.svelte'
import { change, changeAll, type Step } from './sync.svelte'
import { expand, type Given, type TemplateData } from './templates'
import { toast } from './toasts.svelte'
import type { Project, Task, Template } from './types'

/** The dialog that is open. There is one, as it can be opened from menus that close. */
export const templateDialog = $state<{ open: { use: true; template?: Pick<Template, 'name' | 'data'> & { id?: string }; /** Where to add it, unless changed. */ to?: string } | { save: Project | Task } | null }>({ open: null })

export const findTemplate = (id: string | undefined) => store.templates.find((template) => template.id === id)

/**
 * Which template a project was made from, and for which day. Remembered on this device. Those that are only there to
 * change a template are also marked on the server, for other devices.
 */
interface Origin {
  template: string
  day: string
  /** The project is only there to change the template. */
  editing?: boolean
  /** The server knows that too, so it decides until when. Not for those from before it did. */
  told?: boolean
  given?: Given
}
const ORIGINS = 'template-origins'
const storedOrigins = (): Record<string, Origin> => {
  try {
    return JSON.parse(localStorage.getItem(ORIGINS) ?? '{}')
  } catch {
    return {}
  }
}
const origins = $state(storedOrigins())
const updateDrafts = () => (drafts.projects = Object.keys(origins).filter((id) => origins[id].editing && !origins[id].told))
updateDrafts()
/** Take over what other tabs did. */
function readOrigins() {
  const stored = storedOrigins()
  for (const id of Object.keys(origins)) if (!(id in stored)) delete origins[id]
  Object.assign(origins, stored)
  updateDrafts()
}
addEventListener('storage', ({ key }) => { if (key === ORIGINS) readOrigins() })
function setOrigin(projectId: string, origin?: Origin) {
  readOrigins()
  if (origin) origins[projectId] = origin
  else delete origins[projectId]
  updateDrafts()
  keep(ORIGINS, JSON.stringify(origins))
}
export function originOf(projectId: string): Origin | undefined {
  const project = findProject(projectId)
  const known = origins[projectId]
  // Someone can have kept the project on another device.
  if (known?.editing && known.told && project && !project.editing) return { ...known, editing: false }
  return known ?? (project?.editing ? { ...project.editing, editing: true } : undefined)
}
export function forgetOrigin(projectId: string) {
  setOrigin(projectId)
}
/** Go on with it as a normal project. */
export function keepProject({ id, name, editing }: Project) {
  forgetOrigin(id)
  if (editing) change('PATCH', `/projects/${id}`, { editing: null }, () => { const project = findProject(id); if (project) project.editing = null }, name)
}

const saveStep = ({ id, name, data }: Template): Step => ({
  method: 'PUT',
  path: `/templates/${id}`,
  body: { name, data },
  name,
  apply: () => {
    store.templates = [...store.templates.filter((other) => other.id !== id), { id, name, data }].sort((a, b) => a.name.localeCompare(b.name))
  },
})
const deleteStep = (id: string): Step => ({
  method: 'DELETE',
  path: `/templates/${id}`,
  apply: () => (store.templates = store.templates.filter((template) => template.id !== id)),
})

/** Save a new template, or over the one with this ID. */
// What the server takes, see templates.rs.
const MOST_TASKS = 2000
const MOST_BYTES = 500_000
const MOST_TOGETHER = 2_000_000
const sizeOf = (data: TemplateData) => new Blob([JSON.stringify(data)]).size

/** Returns whether that is possible. */
export function saveTemplate(name: string, data: TemplateData, id?: string): boolean {
  const size = sizeOf(data)
  const others = store.templates.filter((template) => template.id !== id).reduce((sum, { data }) => sum + sizeOf(data), 0)
  const problem = data.tasks.length > MOST_TASKS || size > MOST_BYTES ? 'This is too much for a template' : size + others > MOST_TOGETHER ? 'There is no room for more templates, delete one first' : ''
  if (problem) {
    toast(problem, { error: true })
    return false
  }
  const previous = findTemplate(id)
  const template = { id: previous?.id ?? newId(), name, data }
  const undo = previous ? saveStep($state.snapshot(previous) as Template) : deleteStep(template.id)
  changeAll([saveStep(template)])
  toast(previous ? `Template “${name}” updated` : `Template “${name}” saved`, { undo: () => changeAll([undo]) })
  return true
}

export const renameTemplate = (template: Template, name: string) => changeAll([saveStep({ ...($state.snapshot(template) as Template), name })])

export async function deleteTemplate({ id, name }: Template) {
  if (!(await askFirst({ title: `Delete the template ${quoted(name)}?`, text: 'Projects made from it stay.', button: 'Delete template', danger: true }))) return
  // As it is now.
  const template = findTemplate(id)
  if (!template) return
  const undo = saveStep($state.snapshot(template) as Template)
  changeAll([deleteStep(template.id)])
  toast('Template deleted', { undo: () => changeAll([undo]) })
}

interface Options {
  /** The project to add it to, or a new one with a name. */
  to: { project_id: string } | { name: string }
  day: string
  template?: string
  editing?: boolean
}

/** Add what is in a template. Goes to the project it ends up in. */
export function applyTemplate(saved: TemplateData, { to, day, template, editing }: Options) {
  const data = $state.snapshot(saved) as TemplateData
  const user = store.user!
  const project: (Pick<Project, 'id' | 'name' | 'color' | 'layout' | 'editing'> & { look?: Project['look'] }) | undefined = 'name' in to ? { id: newId(), name: to.name, color: data.color, layout: data.layout, ...(data.look && { look: data.look }) } : undefined
  const project_id = project?.id ?? (to as { project_id: string }).project_id
  // Join sections that are there already.
  const existing = project ? [] : sectionsOf(project_id)
  const newSections: { id: string; name: string }[] = []
  const sections = data.sections.map((name) => {
    const found = existing.find((section) => section.name.toLowerCase() === name.toLowerCase())
    if (found) return found.id
    const id = newId()
    newSections.push({ id, name })
    return id
  })
  const people = !project && isShared(project_id) ? membersOf(project_id).map(({ id }) => id) : []
  const inputs = expand(data, day, { project_id, sections, people }, newId)
  const at = Date.now()
  const start = last(store.tasks)
  const given = editing ? Object.fromEntries(data.tasks.map(({ day, assignee_id, turns }, i) => [inputs[i].id, { day, assignee_id, turns, due_date: inputs[i].due_date }])) : undefined
  if (template && project && editing) project.editing = { template, day, given }

  change('POST', '/templates/use', { project, project_id, sections: newSections, tasks: inputs.map(({ project_id, ...input }) => ({ ...input, at })) }, () => {
    if (project) {
      store.projects.push({ ...project, owner_id: user.id, position: last(store.projects), is_inbox: false, archived: false, favorite: false })
      store.members[project.id] = [{ id: user.id, name: user.name, email: user.email }]
    }
    for (const section of newSections) store.sections.push({ ...section, project_id, position: last(allSectionsOf(project_id)) })
    const added: Task[] = []
    for (const input of inputs) added.push(newTask(input, added, start + added.length))
    store.tasks.push(...added)
  }, project?.name ?? (data.tasks[0] && nameOf(data.tasks[0])))

  if (template && project) {
    setOrigin(project_id, { template, day, editing, told: editing, given })
  }
  const { is_inbox } = findProject(project_id)!
  go(is_inbox ? '/inbox' : `/project/${project_id}`)
  if (editing) return

  const top = inputs.filter((input) => !('parent_id' in input)).map(({ id }) => id)
  const all = new Set(inputs.map(({ id }) => id))
  const undo: Step[] = project
    ? [{
        method: 'DELETE',
        path: `/projects/${project_id}`,
        apply: () => {
          store.projects = store.projects.filter(({ id }) => id !== project_id)
          store.sections = store.sections.filter((section) => section.project_id !== project_id)
          store.tasks = store.tasks.filter((task) => task.project_id !== project_id)
        },
      }]
    : [
        ...top.map((id): Step => ({
          method: 'DELETE',
          path: `/tasks/${id}`,
          apply: () => (store.tasks = store.tasks.filter((task) => !all.has(task.id))),
        })),
        ...newSections.map(({ id }): Step => ({
          method: 'DELETE',
          path: `/sections/${id}`,
          apply: () => (store.sections = store.sections.filter((section) => section.id !== id)),
        })),
      ]
  toast(project ? `“${project.name}” created` : `${inputs.length === 1 ? 'Task' : `${inputs.length} tasks`} added`, {
    undo: () => {
      changeAll(undo)
      if (project) go('/', true)
    },
  })
}

/** Make a project of a template, to change it and save it again. */
export function editTemplate(template: Template, day: string) {
  // Go on with it when that was started before.
  const started = store.projects.find(({ id }) => { const origin = originOf(id); return origin?.editing && origin.template === template.id })?.id
  if (started) return go(`/project/${started}`)
  applyTemplate(template.data, { to: { name: `${template.name} (template)`.slice(0, 120) }, day, template: template.id, editing: true })
}

