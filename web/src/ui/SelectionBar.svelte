<script lang="ts">
  // What can be done with the selected tasks.
  import { completeTasks, deleteTasks, updateTasks } from '../lib/actions'
  import { clearSelection, selectedTasks } from '../lib/selection.svelte'
  import type { Schedule, Task } from '../lib/types'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'

  const tasks = $derived(selectedTasks())

  /** What the tasks have in common. */
  const common = <K extends keyof Task>(key: K) => (tasks.every((task) => task[key] === tasks[0][key]) ? tasks[0][key] : null)
  const schedule = $derived<Schedule>({ due_date: common('due_date'), due_time: common('due_time'), recurrence: common('recurrence') })
  const labels = $derived(tasks.length ? tasks[0].labels.filter((label) => tasks.every((task) => task.labels.includes(label))) : [])

  function reschedule(value: Schedule) {
    // Only change what was picked, so that times and repeats that differ stay.
    const changed = Object.entries(value).filter(([key, part]) => !value.due_date || part !== schedule[key as keyof Schedule])
    if (changed.length) updateTasks(tasks, () => Object.fromEntries(changed), 'rescheduled')
  }
  function relabel(next: string[]) {
    const added = next.filter((label) => !labels.includes(label))
    const removed = labels.filter((label) => !next.includes(label))
    updateTasks(tasks, (task) => ({ labels: [...new Set([...task.labels, ...added])].filter((label) => !removed.includes(label)) }))
  }
  /** Afterwards, tasks may not be on screen anymore. Never keep those selected. */
  function finish(action: () => void) {
    action()
    clearSelection()
  }
</script>

{#if tasks.length}
  <div class="bar" role="toolbar" aria-label="Selected tasks">
    <strong role="status">{tasks.length} selected</strong>
    <button type="button" class="icon-btn" aria-label="Complete" title="Complete (e)" onclick={() => finish(() => completeTasks(tasks))}><Icon name="check" /></button>
    <Popover label="Schedule">
      {#snippet button()}<Icon name="calendar" />{/snippet}
      {#snippet children(close)}<DatePicker value={schedule} onchange={reschedule} close={() => { close(); clearSelection() }} />{/snippet}
    </Popover>
    <Popover label="Priority">
      {#snippet button()}<Icon name="flag" />{/snippet}
      {#snippet children(close)}
        <PriorityMenu value={common('priority') ?? 0} onpick={(priority) => { close(); finish(() => updateTasks(tasks, () => ({ priority }), 'changed')) }} />
      {/snippet}
    </Popover>
    <Popover label="Labels">
      {#snippet button()}<Icon name="label" />{/snippet}
      {#snippet children()}<LabelMenu value={labels} onchange={relabel} />{/snippet}
    </Popover>
    <Popover label="Move to">
      {#snippet button()}<Icon name="move" />{/snippet}
      {#snippet children(close)}
        <ProjectMenu projectId={common('project_id') ?? ''} sectionId={common('section_id')}
          onpick={(project_id, section_id) => { close(); finish(() => updateTasks(tasks, () => ({ project_id, section_id }))) }} />
      {/snippet}
    </Popover>
    <button type="button" class="icon-btn" aria-label="Delete" title="Delete (Delete)" onclick={() => finish(() => deleteTasks(tasks))}><Icon name="trash" /></button>
    <span class="line"></span>
    <button type="button" class="icon-btn" aria-label="Clear selection" title="Clear selection (Esc)" onclick={clearSelection}><Icon name="close" /></button>
  </div>
{/if}

<style>
  /* At the bottom, in the middle of the page next to the sidebar. */
  .bar {
    position: fixed; bottom: 18px; left: calc(50% + 136px); translate: -50%; z-index: 6; display: flex; align-items: center; gap: 4px; width: max-content; max-width: calc(100vw - 16px); padding: 7px 9px 7px 16px;
    background: var(--bg-raised); border: 1px solid var(--line); border-radius: 13px; box-shadow: var(--shadow); animation: arrive 0.14s ease-out;
  }
  :global(.wide) .bar { left: 50%; }
  @media (max-width: 760px) { .bar { left: 50%; bottom: calc(74px + env(safe-area-inset-bottom)); } }
  strong { margin-right: 8px; font-size: 14px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .line { width: 1px; height: 20px; margin: 0 3px; background: var(--line); }
  @keyframes arrive { from { opacity: 0; transform: translateY(12px); } }
</style>
