<script lang="ts">
  // Everything about a task, for guests who can't change it.
  import { nameOf } from '../lib/prose'
  import { describeRule, formatSchedule } from '../lib/dates'
  import { PRIORITY_NAMES, priorityColor } from '../lib/theme.svelte'
  import Icon from '../ui/Icon.svelte'
  import Linkify from '../ui/Linkify.svelte'
  import Modal from '../ui/Modal.svelte'
  import Row from './Row.svelte'
  import type { GuestTask, View } from './changes'

  interface Props {
    task: GuestTask
    view: View
    ontoggle: (task: GuestTask) => void
    onopen: (task: GuestTask) => void
    onclose: () => void
  }
  let { task, view, ontoggle, onopen, onclose }: Props = $props()

  const done = $derived(task.completed_at !== null)
  const children = $derived(view.tasks.filter(({ parent_id }) => parent_id === task.id))
  const section = $derived(view.sections.find(({ id }) => id === task.section_id))
</script>

<Modal title={nameOf(task)} look={view.look} {onclose}>
  <div class="details">
    {#if task.description}<p class="note"><Linkify text={task.description} /></p>{/if}
    <dl>
      {#if done}<dt>Status</dt><dd>Checked off</dd>{/if}
      {#if task.due_date}<dt>Date</dt><dd>{formatSchedule(task, view.today)}</dd>{/if}
      {#if task.recurrence}<dt>Repeats</dt><dd>{describeRule(task.recurrence)}</dd>{/if}
      {#if task.priority < 4}<dt>Priority</dt><dd><span style:color={priorityColor(task.priority)}><Icon name="flag" size={15} fill /></span>{PRIORITY_NAMES[task.priority]}</dd>{/if}
      {#if section}<dt>Section</dt><dd>{section.name}</dd>{/if}
      {#if task.labels.length}<dt>Labels</dt><dd class="labels">{#each task.labels as label (label)}<span>@{label}</span>{/each}</dd>{/if}
      {#if task.guest_name}<dt>Added by</dt><dd>{task.guest_name}</dd>{/if}
    </dl>
    {#if children.length}
      <h3 class="small muted">Subtasks</h3>
      <ul>{#each children as child (child.id)}<Row task={child} tasks={view.tasks} can={view.can} today={view.today} {ontoggle} {onopen} />{/each}</ul>
    {:else if !task.description && !task.due_date && !task.labels.length && task.priority === 4 && !section}
      <p class="muted">There is nothing more to know about this one.</p>
    {/if}
    <div class="row">
      {#if view.can.complete}<button type="button" class="btn primary" onclick={() => { ontoggle(task); onclose() }}>{done ? 'Uncheck' : 'Check off'}</button>{/if}
      <button type="button" class="btn" onclick={onclose}>Close</button>
    </div>
  </div>
</Modal>

<style>
  .details { display: grid; gap: 14px; padding: 8px 18px 18px; }
  .note { white-space: pre-wrap; overflow-wrap: anywhere; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 7px 18px; margin: 0; }
  dl:empty { display: none; }
  dt { color: var(--muted); }
  dd { display: flex; align-items: center; gap: 6px; min-width: 0; margin: 0; overflow-wrap: anywhere; }
  .labels { flex-wrap: wrap; gap: 0 10px; color: var(--accent); }
  h3 { margin-bottom: -10px; }
</style>
