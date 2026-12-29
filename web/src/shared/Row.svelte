<script lang="ts">
  import { isOverdue } from '../lib/chores'
  import { describeRule, formatSchedule } from '../lib/dates'
  import { priorityColor } from '../lib/theme.svelte'
  import Icon from '../ui/Icon.svelte'
  import Linkify from '../ui/Linkify.svelte'
  import Self from './Row.svelte'
  import type { GuestTask, View } from './changes'

  interface Props {
    task: GuestTask
    /** All of them, to find subtasks. */
    tasks: GuestTask[]
    can: View['can']
    today: string
    ontoggle: (task: GuestTask) => void
    onedit?: (task: GuestTask) => void
  }
  let { task, tasks, can, today, ontoggle, onedit }: Props = $props()

  const done = $derived(task.completed_at !== null)
  const children = $derived(tasks.filter(({ parent_id }) => parent_id === task.id))
  const urgency = $derived(done || !task.due_date || task.due_date > today ? '' : isOverdue(task, today) ? 'overdue' : task.due_date < today ? '' : 'today')
  // The whole row does what someone most likely wants.
  const action = $derived(can.change && onedit && !done ? 'edit' : can.complete ? 'toggle' : null)
  function onclick(event: MouseEvent) {
    if ((event.target as Element).closest('a, button')) return
    if (action === 'edit') onedit!(task)
    else if (action === 'toggle') ontoggle(task)
  }
</script>

{#snippet text()}<span class="content">{task.content}</span>{/snippet}

<li>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class={['task', { done, action }]} data-task={task.id} {onclick}>
    {#if can.complete}
      <button type="button" class={['check', { important: task.priority < 4 }]} style:--color={priorityColor(task.priority)} aria-label="{done ? 'Uncheck' : 'Check off'} {task.content}" onclick={() => ontoggle(task)}><Icon name="check" size={15} /></button>
    {:else}
      <span class="bullet" style:background={priorityColor(task.priority)}>{#if done}<Icon name="check" size={13} />{/if}</span>
    {/if}
    <div class="grow">
      {#if action === 'edit'}<button type="button" class="name" aria-label="Change {task.content}" onclick={() => onedit!(task)}>{@render text()}</button>{:else}{@render text()}{/if}
      {#if task.description && !done}<p class="description muted small prose"><Linkify text={task.description} /></p>{/if}
      {#if !done && (task.due_date || task.labels.length || task.guest_name)}
        <p class="meta muted">
          {#if task.due_date}<span class={urgency} title={task.recurrence ? describeRule(task.recurrence) : undefined}><Icon name="calendar" size={13} />{formatSchedule(task, today)}{#if task.recurrence}<Icon name="repeat" size={13} />{/if}</span>{/if}
          {#each task.labels as label (label)}<span class="label">@{label}</span>{/each}
          {#if task.guest_name}<span><Icon name="user" size={13} />{task.guest_name}</span>{/if}
        </p>
      {/if}
    </div>
  </div>
  {#if children.length && !done}
    <ul>{#each children as child (child.id)}<Self task={child} {tasks} {can} {today} {ontoggle} {onedit} />{/each}</ul>
  {/if}
</li>

<style>
  ul { padding-left: 34px; }
  .task { display: flex; align-items: flex-start; gap: 12px; margin: 0 -8px; padding: 12px 8px; border-bottom: 1px solid var(--line-soft); }
  .action { cursor: pointer; }
  @media (hover: hover) { .action:hover { background: var(--bg-row); } }
  .check { position: relative; display: grid; place-items: center; flex: none; width: 24px; height: 24px; border: 1.5px solid var(--color); border-radius: 50%; color: transparent; }
  .check::after { content: ''; position: absolute; inset: -11px; }
  .check.important { border-width: 2px; background: color-mix(in srgb, var(--color) 14%, transparent); }
  @media (hover: hover) { .check:hover { color: var(--color); } }
  .done .check { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .bullet { display: grid; place-items: center; flex: none; width: 8px; height: 8px; margin: 8px 4px 0; border-radius: 50%; }
  .done .bullet { width: 18px; height: 18px; margin: 3px 0 0; color: var(--bg); }
  .content { font-size: 16px; line-height: 1.5; overflow-wrap: anywhere; }
  .done .content { color: var(--muted); text-decoration: line-through; }
  .name { display: block; width: 100%; }
  .description { white-space: pre-wrap; overflow-wrap: anywhere; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 12px; font-size: 13px; }
  .meta span { display: inline-flex; align-items: center; gap: 4px; }
  .meta .overdue { color: var(--danger); }
  .meta .today { color: var(--today); font-weight: 600; }
  .meta .label { color: var(--accent); }
</style>
