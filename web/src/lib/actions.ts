// Everything the user can change, also while offline. Each of these predicts what
// the server is going to do. The state is loaded again after, so a prediction
// only has to be right enough until then.

import { nameOf } from './prose'
import { relink } from './references'
import { askFirst, quoted, type Question } from './question.svelte'
import { toRestore } from './reopened'
import { SvelteSet } from 'svelte/reactivity'
import { markFresh } from './fresh.svelte'
import { nextTurn, isFlexible, repeating, type Repeat } from './chores'
import { formatDate } from './dates'
import { newId } from './id'
import { nextOccurrence, ruleAfter } from './recurrence'
import { formatWait, movedAlong } from './waiting'
import { withHidden } from './order'
import { allSectionsOf, ancestorsOf, descendantsOf, inbox, isShared, membersOf, person, store, subtasksOf, task as findTask } from './store.svelte'
import { HOLD_SECONDS, change, changeAll, deleteLater, type Step } from './sync.svelte'
import { go, route } from './router.svelte'
import { dismissUndo, toast } from './toasts.svelte'
import type { Label, Project, Section, Task } from './types'

export { newId }

export const last = (items: { position: number }[]) => Math.max(0, ...items.map(({ position }) => position)) + 1

// Tasks.

export type TaskInput = Partial<
  Omit<Task, 'id' | 'created_by' | 'position' | 'completed_at' | 'created_at' | 'comment_count' | 'last_done_at' | 'guest_name'>
>

export const addTask = (input: TaskInput & { content: string }) => addTasks([input])[0]

/** Add several tasks at once, given parents first. */
export function addTasks(inputs: NewTask[]): Task[] {
  const added: Task[] = []
  let position = last(store.tasks)
  const steps = inputs.map((input): Step => {
    const task = newTask(input, added, position++)
    added.push(task)
    // A parent decides the project, unless it is gone by then.
    return { method: 'POST', path: '/tasks', body: { ...input, project_id: task.project_id, id: task.id, at: task.created_at }, name: input.content, apply: () => store.tasks.push(task) }
  })
  changeAll(steps)
  markFresh(added.map(({ id }) => id))
  return added
}

export type NewTask = TaskInput & { content: string; id?: string }

export function newTask(input: NewTask, added: Task[], position: number): Task {
  const at = Date.now()
  const { parent_id = null } = input
  const parent = findTask(parent_id) ?? added.find((task) => task.id === parent_id)
  return {
    description: '',
    priority: 4,
    due_date: null,
    due_time: null,
    recurrence: null,
    assignee_id: null,
    turns: [],
    wait_until: null,
    waits_for: null,
    labels: [],
    section_id: null,
    parent_id: null,
    project_id: inbox().id,
    ...input,
    ...(parent && { project_id: parent.project_id, section_id: parent.section_id }),
    id: input.id ?? newId(),
    created_by: store.user!.id,
    position,
    completed_at: null,
    created_at: at,
    comment_count: 0,
    last_done_at: null,
    guest_name: null,
  }
}

/** Copy a task along with its open subtasks. */
export function duplicateTask(task: Task): Task {
  const copies = new Map<string, string>()
  const open = (id: string): Task[] => subtasksOf(id).filter((child) => child.completed_at === null)
  const copied = (each: Task): Task[] => [each, ...open(each.id).flatMap(copied)]
  /** Links to others keep going to the original. */
  const ids = new Map(copied(task).map(({ id }) => [id, newId()]))
  const within = new Set(descendantsOf(task.id).map(({ id }) => id))
  /** Copied subtasks wait for each other, as far as those are added before. */
  const other = (id: string | null) => (id && within.has(id) ? (copies.get(id) ?? null) : id)
  const copy = ({ id: original, content, description, priority, project_id, section_id, due_date, due_time, recurrence, assignee_id, turns, labels, wait_until, waits_for }: Task, parent_id: string | null): NewTask[] => {
    const id = ids.get(original)!
    copies.set(original, id)
    return [{ id, content: relink(content, ids), description: relink(description, ids), priority, project_id, section_id, parent_id, due_date, due_time, recurrence, assignee_id, turns: [...(turns ?? [])], labels: [...labels], wait_until, waits_for: other(waits_for) }, ...open(original).flatMap((child) => copy(child, id))]
  }
  return addTasks(copy(task, task.parent_id))[0]
}

function applyInput(task: Task, input: TaskInput) {
  const moves = (input.project_id ?? task.project_id) !== task.project_id || (input.section_id !== undefined && input.section_id !== task.section_id)
  Object.assign(task, input)
  if (!task.due_date) task.due_time = task.recurrence = null
  if (moves) {
    if (task.parent_id && !input.parent_id) task.parent_id = null
    for (const each of [task, ...descendantsOf(task.id)]) {
      each.project_id = task.project_id
      each.section_id = task.section_id
      if (each.assignee_id && !person(each.project_id, each.assignee_id)) each.assignee_id = null
      each.turns = keepMembers(each.turns, each.project_id)
    }
  }
}

/** Leave out who isn't in the project. Nobody takes turns alone. */
function keepMembers(turns: string[] | undefined, projectId: string): string[] {
  const left = (turns ?? []).filter((id) => person(projectId, id))
  return left.length > 1 ? left : []
}

const updateStep = ({ id, content }: Task, input: TaskInput): Step => ({
  method: 'PATCH',
  path: `/tasks/${id}`,
  body: input,
  name: content,
  apply: () => {
    const task = findTask(id)
    if (task) applyInput(task, input)
  },
})

export const updateTask = (task: Task, input: TaskInput) => changeAll([updateStep(task, input)])

/** Let people take turns with a task, starting with who does it now. */
export function setTurns(task: Task, turns: string[], repeat?: Repeat) {
  const starts = !turns.length || turns.includes(task.assignee_id ?? '') ? task.assignee_id : turns[0]
  updateTask(task, { turns, assignee_id: starts, ...(repeat && repeating(task, repeat, store.today)) })
}

/** Pass a task on to who is next, without completing it. */
export function skipTurn(task: Task) {
  const next = nextTurn(task, membersOf(task.project_id))
  if (!next) return
  const { assignee_id } = task
  updateTask(task, { assignee_id: next.id })
  toast(`Passed on to ${next.name}`, { undo: () => updateTask(task, { assignee_id }) })
}

const count = (tasks: Task[]) => (tasks.length === 1 ? 'Task' : `${tasks.length} tasks`)

/** Subtasks go along with their task, so leave them out when that is included. */
function withoutSubtasks(tasks: Task[]) {
  const ids = new Set(tasks.map(({ id }) => id))
  return tasks.filter((task) => !ancestorsOf(task).some(({ id }) => ids.has(id)))
}

const copyOf = <T>(value: T): T => (Array.isArray(value) ? ([...value] as T) : value)

/** What to set to take back an input. Leaves the rest alone, as others may change that meanwhile. */
function before(task: Task, input: TaskInput): TaskInput {
  const { due_date, due_time, recurrence, wait_until = null, waits_for = null, project_id, section_id, parent_id, assignee_id, turns = [] } = task
  const has = (...names: (keyof TaskInput)[]) => names.some((name) => input[name] !== undefined)
  const same = Object.fromEntries(Object.keys(input).map((name) => [name, copyOf(task[name as keyof Task])]))
  return {
    ...same,
    ...(has('due_date', 'due_time', 'recurrence') && { due_date, due_time, recurrence }),
    ...(has('wait_until', 'waits_for') && { wait_until, waits_for }),
    ...(has('project_id', 'section_id') && { project_id, section_id, parent_id, assignee_id, turns: [...turns], waits_for }),
  }
}

/** Also what is below these, for after they are back. */
const undoMove = (tasks: Task[]): Step[] =>
  tasks.flatMap(({ id }) => descendantsOf(id)).flatMap((task) => {
    const { assignee_id, turns = [] } = task
    return assignee_id || turns.length ? [updateStep({ ...task }, { assignee_id, turns: [...turns] })] : []
  })

/** Change several tasks. Can be undone when it says what was `done`. */
export function updateTasks(tasks: Task[], input: (task: Task) => TaskInput, done?: string) {
  const steps = tasks.map((task) => ({ task, input: input(task) }))
  // Moving a subtask by itself takes it out of its task.
  const moves = steps.some(({ input }) => input.project_id)
  const included = moves ? withoutSubtasks(tasks) : tasks
  const undo = moves
    ? [...steps.map(({ task, input }) => updateStep({ ...task }, before(task, input))), ...undoMove(included)]
    : steps.map(({ task, input }) => updateStep({ ...task }, before(task, input)))
  const chosen = new Set(included)
  changeAll(steps.filter(({ task }) => chosen.has(task)).map(({ task, input }) => updateStep(task, input)))
  if (done) toast(`${count(tasks)} ${done}`, { undo: () => changeAll(undo) })
}

/** Change the labels that tasks have in common, and keep their others. */
export function relabelTasks(tasks: Task[], common: string[], next: string[]) {
  const added = next.filter((label) => !common.includes(label))
  const removed = common.filter((label) => !next.includes(label))
  updateTasks(tasks, (task) => ({ labels: [...new Set([...task.labels, ...added])].filter((label) => !removed.includes(label)) }), 'changed')
}

/** Move tasks to a project, for when that isn't on screen. Can be undone. */
export function moveTasks(tasks: Task[], project_id: string, section_id: string | null) {
  const moved = withoutSubtasks(tasks).filter((task) => task.parent_id || task.project_id !== project_id || task.section_id !== section_id)
  const place = section_id ? store.sections.find(({ id }) => id === section_id) : store.projects.find(({ id }) => id === project_id)
  if (!moved.length || !place) return
  const undo = [...moved.map((task) => updateStep({ ...task }, before(task, { project_id }))), ...undoMove(moved)]
  changeAll(moved.map((task) => updateStep(task, { project_id, section_id })))
  toast(`${count(moved)} moved to ${place.name}`, { undo: () => changeAll(undo) })
}

/** Hide tasks until a day, until another task is done, or both. */
export function waitTasks(tasks: Task[], input: Pick<TaskInput, 'wait_until' | 'waits_for'>) {
  const until = formatWait({ wait_until: input.wait_until ?? null, waits_for: input.waits_for ?? null }, store.today, (id) => findTask(id)?.content)
  updateTasks(tasks, () => input, until ? `hidden ${until}` : 'no longer waiting')
}

/** Which other tasks wait for one of these. */
const waitersOf = (ids: Set<string>) =>
  store.tasks.flatMap(({ id, waits_for }) => (waits_for && ids.has(waits_for) && !ids.has(id) ? [[id, waits_for] as [string, string]] : []))
const release = (waiters: [string, string][]) => {
  for (const [id] of waiters) {
    const task = findTask(id)
    if (task) task.waits_for = null
  }
}
const waitAgain = (waiters: [string, string][]) => {
  for (const [id, other] of waiters) {
    const task = findTask(id)
    if (task) task.waits_for ??= other
  }
}

/** A task with everything below it, parents first, and what waited for those. */
interface Tree {
  id: string
  tasks: Task[]
  waiters?: [string, string][]
}
// The first step does it for all, as going through everything for each of them takes too long.

const restoreSteps = (trees: Tree[]): Step[] => trees.map(({ id, tasks }, i) => ({
  method: 'POST',
  path: `/tasks/${id}/restore`,
  name: tasks.find((task) => task.id === id)?.content,
  apply: () => {
    gone.delete(id)
    if (i) return
    const here = new Set(store.tasks.map((task) => task.id)), sections = new Set(store.sections.map((section) => section.id))
    const back: Task[] = []
    for (const task of trees.flatMap(({ tasks }) => tasks)) {
      if (here.has(task.id)) continue
      back.push({ ...task, section_id: sections.has(task.section_id!) ? task.section_id : null, parent_id: here.has(task.parent_id!) ? task.parent_id : null })
      here.add(task.id)
    }
    store.tasks = store.tasks.concat(back)
    waitAgain(trees.flatMap(({ waiters = [] }) => waiters))
  },
}))

/** What deleting some tasks takes, and how to get them back. */
function removal(ids: string[]) {
  const below = ids.map((id) => descendantsOf(id))
  const within = new Map(ids.flatMap((id, i) => [id, ...below[i].map((task) => task.id)].map((each) => [each, i] as const)))
  const found = new Map(store.tasks.filter((task) => within.has(task.id)).map((task) => [task.id, task]))
  const trees = ids.map((id, i): Required<Tree> => ({ id, tasks: [found.get(id) ?? [], below[i]].flat(), waiters: [] }))
  for (const { id, waits_for } of store.tasks) {
    const tree = waits_for ? within.get(waits_for) : undefined
    if (tree !== undefined && within.get(id) !== tree) trees[tree].waiters.push([id, waits_for!])
  }
  const remove = trees.map(({ id }, i): Step => ({
    method: 'DELETE',
    path: `/tasks/${id}`,
    apply: () => {
      gone.add(id)
      if (i) return
      store.tasks = store.tasks.filter((task) => !within.has(task.id))
      release(trees.flatMap(({ waiters }) => waiters))
    },
  }))
  return { remove, restore: () => restoreSteps(trees) }
}

/** Restore from the trash, given a task followed by its subtasks. */
export const restoreTask = (tasks: Task[]) => changeAll(restoreSteps([{ id: tasks[0].id, tasks }]))

/** Completed tasks that were deleted. Those are not part of the state, so lists leave these out. */
export const gone = new SvelteSet<string>()

/** Delete what was only just added. */
export const takeBack = (ids: string[]) => changeAll(removal(ids.filter((id) => findTask(id))).remove)

export const deleteTask = (task: Task) => deleteTasks([task])

export function deleteTasks(tasks: Task[]) {
  const { remove, restore } = removal(withoutSubtasks(tasks).map(({ id }) => id))
  const text = `${count(tasks)} deleted`
  changeAll(remove)
  toast(text, { undo: () => changeAll(restore()) })
}

export const completeTask = (task: Task) => completeTasks([task])

/** Complete a repeating task for good, instead of moving it to the next time. */
export function completeForever(task: Task) {
  const before = { ...task }
  updateTask(task, { recurrence: null })
  completeTasks([findTask(task.id)!], { text: 'Completed for good', undo: updateStep(before, { recurrence: before.recurrence }) })
}

/** Returns how to undo it, which is offered in a message too. */
export function completeTasks(tasks: Task[], special?: { text: string; undo: Step }) {
  const { today } = store
  const at = Date.now()
  const included = withoutSubtasks(tasks).map((task) => {
    const { recurrence, due_date } = task
    const done = descendantsOf(task.id).flatMap(({ id, completed_at }) => (completed_at ? [{ id, completed_at }] : []))
    const waiters = waitersOf(new Set([task.id, ...descendantsOf(task.id).map(({ id }) => id)]))
    return { task: { ...task }, done, waiters, next: recurrence && due_date ? nextOccurrence(recurrence, due_date, today) : null, turn: nextTurn(task, membersOf(task.project_id)) }
  })
  const ready = included.flatMap(({ waiters }) => waiters).map(([id]) => findTask(id)!).filter(({ wait_until }) => (wait_until ?? '') <= today)
  const follows = !ready.length ? '' : ready.length === 1 ? `, “${nameOf(ready[0])}” is up next` : `, ${ready.length} more tasks are up next`
  const text = `${special?.text ?? `${count(tasks)} completed`}${follows}`
  changeAll(
    included.map(({ task: { id, content, due_date }, next, turn, waiters }) => ({
      method: 'POST',
      path: `/tasks/${id}/complete`,
      body: { today, due_date, at },
      name: content,
      apply: () => {
        const local = findTask(id)
        if (local) local.last_done_at = at
        if (local && next) {
          local.wait_until = movedAlong(local.wait_until, local.due_date!, next)
          local.recurrence = ruleAfter(local.recurrence!, local.due_date!, next)
          local.due_date = next
          if (turn) local.assignee_id = turn.id
          release(waiters)
          for (const child of descendantsOf(id)) child.completed_at = null
        } else {
          for (const item of [local, ...descendantsOf(id)]) if (item) item.completed_at ??= at
        }
      },
    })),
  )
  const [{ task: first, next, turn }] = included
  const again = next && `${turn ? `${turn.name} is next, ` : isFlexible(first) ? 'again ' : 'next up '}${isFlexible(first) ? 'around ' : ''}${formatDate(next, today)}`
  const undo = () => changeAll([...included.map(({ task, done, next, waiters }) => (next ? undoOccurrence(task, done, waiters) : reopenStep({ ...task, completed_at: at }, true))), ...(special ? [special.undo] : [])])
  toast(tasks.length === 1 && again ? `Done, ${again}${follows}` : text, { undo, icon: 'check' })
  return undo
}

/** Take back completing an occurrence of a recurring task. */
const undoOccurrence = ({ id, content, due_date, assignee_id, last_done_at, wait_until }: Task, done: { id: string; completed_at: number }[], released: [string, string][]): Step => ({
  method: 'POST',
  path: `/tasks/${id}/reopen?due_date=${due_date}&own=true`,
  body: { done, assignee_id, wait_until, released },
  name: content,
  apply: () => {
    const task = findTask(id)
    if (task) Object.assign(task, { due_date, last_done_at, wait_until }, task.turns?.length && { assignee_id })
    waitAgain(released)
    // Its subtasks were reopened for the next time.
    for (const { id, completed_at } of done) {
      const child = findTask(id)
      if (child) child.completed_at = completed_at
    }
  },
})

/** Only if it's our `own`, when undoing that. Someone else may have done it for real meanwhile. */
const reopenStep = (task: Task, own = false): Step => ({
  method: 'POST',
  path: `/tasks/${task.id}/reopen${own ? '?own=true' : ''}`,
  name: task.content,
  apply: () => {
    const { id, completed_at } = task
    if (!findTask(id)) store.tasks.push({ ...task })
    const along = descendantsOf(id).filter((item) => item.completed_at === completed_at)
    for (const item of [findTask(id)!, ...ancestorsOf(task), ...along]) item.completed_at = null
  },
})

/** Complete a task again as it was, without moving on when it repeats. */
const completeAgain = ({ id, content, due_date, completed_at }: Task): Step => ({
  method: 'POST',
  path: `/tasks/${id}/complete`,
  body: { today: store.today, due_date, at: completed_at, again: true },
  name: content,
  apply: () => {
    for (const item of [findTask(id), ...descendantsOf(id)]) if (item) item.completed_at ??= completed_at
  },
})

/** Others that are completed may not be part of the state, so pass those that are known. */
export function reopenTask(task: Task, others: Task[] = []) {
  const before = toRestore({ ...task }, (id) => findTask(id) ?? others.find((other) => other.id === id))
  changeAll([reopenStep(task)])
  toast('Task reopened', { undo: () => changeAll(before.map(completeAgain)) })
}

/** Order tasks, moving one of them to another section or project if needed. */
export function reorderTasks(ids: string[], moved?: { task_id: string; project_id: string; section_id: string | null }) {
  ids = withHidden(ids, store.tasks, moved)
  const from = moved && findTask(moved.task_id)
  const stays = from && from.project_id === moved.project_id && from.section_id === moved.section_id
  const target = stays ? undefined : moved
  change('POST', '/tasks/reorder', { ids, target }, () => {
    if (target && from) applyInput(from, { project_id: target.project_id, section_id: target.section_id })
    const positions = new Map(ids.map((id, position) => [id, position]))
    for (const task of store.tasks) task.position = positions.get(task.id) ?? task.position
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

export function updateComment(task: Task, id: string, content: string) {
  change('PATCH', `/comments/${id}`, { content }, () => {
    store.comments[task.id] = (store.comments[task.id] ?? []).map((comment) => (comment.id === id ? { ...comment, content } : comment))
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

export function addProject(input: Pick<Project, 'name' | 'color' | 'layout' | 'look'>): string {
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
  change('PATCH', `/projects/${project.id}`, input, () => applyProject(project, input), project.name)

export function archiveProject(project: Project, archived = true) {
  updateProject(project, { archived })
  toast(`“${project.name}” ${archived ? 'archived' : 'is back'}`, { undo: () => {
    const found = store.projects.find(({ id }) => id === project.id)
    if (found) updateProject(found, { archived: !archived })
  } })
}

/** What someone calls it goes before what it's called for everyone. */
export function applyProject(project: Project, { name, color, ...input }: Partial<Project>) {
  const shared = { name: name ?? project.shared_name ?? project.name, color: color ?? project.shared_color ?? project.color }
  Object.assign(project, input)
  const { own_name, own_color } = project
  Object.assign(project, {
    name: own_name ?? shared.name, color: own_color ?? shared.color,
    shared_name: own_name ? shared.name : undefined, shared_color: own_color ? shared.color : undefined,
  })
}

function forgetProject(id: string) {
  store.projects = store.projects.filter((project) => project.id !== id)
  store.sections = store.sections.filter((section) => section.project_id !== id)
  store.tasks = store.tasks.filter((task) => task.project_id !== id)
}

export const deleteProject = ({ id }: Project) =>
  change('DELETE', `/projects/${id}`, undefined, () => forgetProject(id))

/** Shows a message to undo it. The server only hears about it once that is gone. */
export function deleteProjectWithUndo({ id, name }: Project) {
  // That could put tasks back in this project, right before it's deleted.
  dismissUndo()
  const index = store.projects.findIndex((project) => project.id === id)
  const gone = { project: store.projects[index], sections: allSectionsOf(id), tasks: store.tasks.filter((task) => task.project_id === id) }
  const deletion = deleteLater(`/projects/${id}`, name, () => forgetProject(id), () => {
    if (store.projects.some((project) => project.id === id)) return
    store.projects.splice(index, 0, gone.project)
    store.sections.push(...gone.sections)
    store.tasks.push(...gone.tasks)
  })
  const undo = async () => {
    if (await deletion.undo()) go(`/project/${id}`)
    else toast('It’s too late to undo that', { error: true })
  }
  // Undoing it starts before the message goes away, which would send it.
  let undoing = false
  toast(`“${name}” deleted`, { undo: () => { undoing = true; void undo() }, ongone: () => undoing || deletion.send(), seconds: 10, most: HOLD_SECONDS - 5 })
}

/** Asks first. Stays on the page when it's gone already, or when they went to another one. */
async function askAndLeave({ id }: Project, question: Question, run: (project: Project) => void) {
  const { path } = route
  if (!(await askFirst(question))) return
  const project = store.projects.find((project) => project.id === id)
  if (!project) return
  run(project)
  if (route.path === path && path === `/project/${id}`) go('/today')
}
export const confirmDeleteProject = (project: Project) =>
  askAndLeave(project, { title: `Delete ${quoted(project.name)}?`, text: `Everything in it is deleted too${isShared(project.id) ? ', for everyone in it' : ''}. You can only undo this right after.`, button: 'Delete project', danger: true }, deleteProjectWithUndo)
export const confirmLeaveProject = (project: Project) =>
  askAndLeave(project, { title: `Leave ${quoted(project.name)}?`, text: 'You need a new invite to get back in.', button: 'Leave project', danger: true }, (project) => removeMember(project, store.user!.id))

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
      if (task.project_id !== id) continue
      if (task.assignee_id === memberId) task.assignee_id = task.turns?.length ? task.turns[(task.turns.indexOf(memberId) + 1) % task.turns.length] : null
      task.turns = keepMembers(task.turns, id)
    }
  })

export function addSection({ id: project_id }: Project, name: string) {
  const id = newId()
  change('POST', `/projects/${project_id}/sections`, { id, name }, () => {
    store.sections.push({ id, project_id, name, position: last(allSectionsOf(project_id)) })
  }, name)
  return id
}

export const renameSection = (section: Section, name: string) =>
  change('PATCH', `/sections/${section.id}`, { name }, () => (section.name = name), name)

const putSectionAway = (section: Section, archived: boolean) =>
  change('PATCH', `/sections/${section.id}`, { archived }, () => {
    const found = store.sections.find(({ id }) => id === section.id)
    if (found) found.archived = archived
  }, section.name)

export function archiveSection(section: Section, archived = true) {
  putSectionAway(section, archived)
  toast(`“${section.name}” ${archived ? 'archived' : 'is back'}`, { undo: () => putSectionAway(section, !archived) })
}

export const reorderSections = ({ id }: Project, ids: string[]) =>
  change('POST', `/projects/${id}/sections/reorder`, { ids }, () => {
    for (const section of allSectionsOf(id)) if (ids.includes(section.id)) section.position = ids.indexOf(section.id)
  })

export const deleteSection = ({ id }: Section) =>
  change('DELETE', `/sections/${id}`, undefined, () => {
    store.sections = store.sections.filter((section) => section.id !== id)
    store.tasks = store.tasks.filter((task) => task.section_id !== id)
  })

// Labels.

/** Change the settings of a label, and its name when it had a `previous` one. */
export function saveLabel(label: Label, previous?: string) {
  change('PUT', '/labels', { ...label, previous }, () => {
    const { name } = label
    store.labels = [...store.labels.filter((other) => other.name !== name && other.name !== previous), { ...label }]
    if (!previous || previous === name) return
    for (const task of store.tasks) {
      if (task.labels.includes(previous)) task.labels = [...new Set(task.labels.map((other) => (other === previous ? name : other)))].sort()
    }
  }, `@${label.name}`)
}

/** Ask to take a label off all tasks. Returns whether that was done. */
export async function confirmDeleteLabel(name: string): Promise<boolean> {
  const tasks = store.tasks.filter((task) => task.labels.includes(name))
  const others = tasks.some((task) => isShared(task.project_id)) ? ', also for others in projects you share' : ''
  const effect = tasks.length ? `It is taken off ${tasks.length === 1 ? 'a task' : `${tasks.length} tasks`}${others}. The tasks themselves stay.` : 'No open task has it.'
  if (!(await askFirst({ title: `Delete the label ${quoted(name)}?`, text: effect, button: 'Delete label', danger: true }))) return false
  change('DELETE', '/labels', { name }, () => {
    store.labels = store.labels.filter((label) => label.name !== name)
    for (const task of store.tasks) {
      if (task.labels.includes(name)) task.labels = task.labels.filter((other) => other !== name)
    }
  })
  toast('Label deleted')
  return true
}
