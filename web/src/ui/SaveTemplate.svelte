<script lang="ts">
  // Save a project, or a task with its subtasks, as a template.
  import { nameOf, plainOf } from '../lib/prose'
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { daysBetween, formatDate } from '../lib/dates'
  import { byPosition, descendantsOf, isPutAway, project as findProject, sectionsOf, store } from '../lib/store.svelte'
  import { findTemplate, originOf, saveTemplate } from '../lib/template-actions.svelte'
  import { describe, describeDay, longDate, snapshot, suggestDay } from '../lib/templates'
  import type { Project, Task } from '../lib/types'
  import Modal from './Modal.svelte'

  let { of, onclose }: { of: Project | Task; onclose: () => void } = $props()

  const source = untrack(() => $state.snapshot(of) as Project | Task)
  const task = 'content' in source ? source : undefined
  const project = task ? findProject(task.project_id)! : (source as Project)
  const origin = task ? undefined : originOf(project.id)
  const original = findTemplate(origin?.template)

  let replaces = $state(original?.id ?? '')
  let name = $state(original?.name ?? (task ? nameOf(task) : project.name).slice(0, 120))
  let tasks = $state.raw<Task[]>(task ? [task, ...descendantsOf(task.id)] : store.tasks.filter(({ project_id }) => project_id === project.id))
  let include = $state<boolean>()
  let picked = $state(origin?.day ?? '')
  // We only have open tasks at hand. Without a connection it's just those.
  if (!task) api<Task[]>('GET', `/templates/source/${project.id}`).then((all) => (tasks = all), () => {})

  const isOpen = ({ id, completed_at }: Task) => !completed_at || id === task?.id
  const completed = $derived(tasks.filter((item) => !isOpen(item)).length)
  // Such as a packing list where everything was checked off.
  const withCompleted = $derived(include ?? completed === tasks.length)
  const chosen = $derived(tasks.filter((item) => (withCompleted || isOpen(item)) && (!!task || !isPutAway(item))))
  const kind = task ? 'task' : (original?.data.kind ?? 'project')
  const day = $derived(picked || suggestDay(chosen, kind))
  const data = $derived(snapshot({ kind, color: project.color, layout: project.layout, look: project.look, sections: task ? [] : sectionsOf(project.id), tasks: chosen }, day ?? store.today))
  const dated = $derived(chosen.filter(({ due_date }) => due_date).sort((a, b) => a.due_date!.localeCompare(b.due_date!) || byPosition(a, b)))
  const SHOWN = 6

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!name.trim()) return
    if (saveTemplate(name.trim(), data, replaces || undefined)) onclose()
  }
  const choose = () => (name = findTemplate(replaces)?.name ?? name)
</script>

<Modal title="Save as template" {onclose} width={440}>
  <form onsubmit={submit}>
    <p class="muted">Keeps a copy to use again later. {describe(data)}.</p>
    {#if store.templates.length}
      <label class="stack">Save as
        <select class="field" bind:value={replaces} onchange={choose}>
          <option value="">A new template</option>
          <optgroup label="Replace">{#each store.templates as { id, name } (id)}<option value={id}>{name}</option>{/each}</optgroup>
        </select>
      </label>
    {/if}
    <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={name} /></label>
    {#if completed}
      <label class="row"><input type="checkbox" checked={withCompleted} onchange={(event) => (include = event.currentTarget.checked)} />Include {completed === 1 ? 'a completed task' : `${completed} completed tasks`}</label>
    {/if}
    {#if day}
      <div class="dates">
        <label class="stack">Dates count from
          <input class="field" type="date" required value={day} onchange={(event) => (picked = event.currentTarget.value)} />
        </label>
        <p class="small muted">Such as the day you leave. You pick that day again when using the template.</p>
        <ul class="small">
          {#each dated.slice(0, SHOWN) as { id, content, due_date } (id)}
            <li><span class="truncate grow">{plainOf(content)}</span><span class="muted" title={longDate(due_date!)}>{describeDay(daysBetween(day, due_date!))}</span></li>
          {/each}
          {#if dated.length > SHOWN}<li class="muted">and {dated.length - SHOWN} more, up to {formatDate(dated.at(-1)!.due_date!, store.today)}</li>{/if}
        </ul>
      </div>
    {/if}
    <button class="btn primary">{replaces ? 'Update template' : 'Save template'}</button>
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  form > * { min-width: 0; }
  .field { height: 40px; }
  .dates { display: grid; gap: 6px; }
  ul { margin-top: 4px; padding: 6px 12px; border: 1px solid var(--line); border-radius: 10px; }
  li { display: flex; gap: 12px; padding: 4px 0; }
  li span:last-child { flex: none; }
</style>
