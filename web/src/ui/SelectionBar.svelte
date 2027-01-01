<script lang="ts">
  // What can be done with the selected tasks.
  import { onDestroy, untrack } from 'svelte'
  import { completeTasks, deleteTasks, moveTasks, updateTasks } from '../lib/actions'
  import { resume } from '../lib/keys'
  import { clearSelection, isChoosing, selectedCompleted, selectedTasks } from '../lib/selection.svelte'
  import { Rescheduling } from '../lib/rescheduling.svelte'
  import { hint } from '../lib/shortcuts.svelte'
  import type { Schedule, Task } from '../lib/types'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import TaskMenu from './TaskMenu.svelte'

  const tasks = $derived(selectedTasks())
  const completed = $derived(selectedCompleted())

  /** What the tasks have in common. */
  const common = <K extends keyof Task>(key: K) => (tasks.every((task) => task[key] === tasks[0][key]) ? tasks[0][key] : null)
  const schedule = $derived<Schedule>({ due_date: common('due_date'), due_time: common('due_time'), recurrence: common('recurrence') })
  const labels = $derived(tasks.length ? tasks[0].labels.filter((label) => tasks.every((task) => task.labels.includes(label))) : [])

  const dates = new Rescheduling()
  let picking = $state(false)
  $effect(() => { if (!picking) untrack(dates.apply) })
  onDestroy(() => queueMicrotask(dates.apply))
  function relabel(next: string[]) {
    const added = next.filter((label) => !labels.includes(label))
    const removed = labels.filter((label) => !next.includes(label))
    updateTasks(tasks, (task) => ({ labels: [...new Set([...task.labels, ...added])].filter((label) => !removed.includes(label)) }), 'changed')
  }
  /** Afterwards, tasks may not be on screen anymore. Never keep those selected. */
  function finish(action: () => void) {
    action()
    clearSelection()
    void resume()
  }
</script>

{#if tasks.length}
  <div class="bar" role="toolbar" aria-label="Selected tasks">
    <strong role="status">{tasks.length} <span>selected</span></strong>
    <button type="button" class="icon-btn" aria-label="Complete" title={hint('Complete', 'e')} onclick={() => finish(() => completeTasks(tasks))}><Icon name="check" /></button>
    <Popover label="Date" bind:open={picking}>
      {#snippet button()}<Icon name="calendar" />{/snippet}
      {#snippet children(close)}<DatePicker value={dates.value ?? schedule} onchange={(change) => dates.pick(tasks, schedule, change)} removable={tasks.some((task) => task.due_date)} close={() => { close(); finish(dates.apply) }} />{/snippet}
    </Popover>
    <Popover class="icon-btn priority" label="Priority">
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
          onpick={(project_id, section_id) => { close(); finish(() => moveTasks(tasks, project_id, section_id)) }} />
      {/snippet}
    </Popover>
    <button type="button" class="icon-btn" aria-label="Delete" title="Delete (Delete)" onclick={() => finish(() => deleteTasks(tasks))}><Icon name="trash" /></button>
    <!-- Where there is no right click. -->
    <Popover class="icon-btn others" label="More actions">
      {#snippet button()}<Icon name="more" />{/snippet}
      {#snippet children(close)}<TaskMenu task={tasks[0]} {close} />{/snippet}
    </Popover>
    <span class="line"></span>
    {@render clear()}
  </div>
{:else if completed.length || isChoosing()}
  <div class="bar" role="toolbar" aria-label="Selected completed tasks">
    <strong role="status">{completed.length} <span>selected</span></strong>
    <button type="button" class="btn" disabled={!completed.length} onclick={() => finish(() => deleteTasks($state.snapshot(completed)))}><Icon name="trash" size={16} />Delete</button>
    <span class="line"></span>
    {@render clear()}
  </div>
{/if}

{#snippet clear()}
  <button type="button" class="icon-btn" aria-label="Clear selection" title="Clear selection (Esc)" onclick={() => finish(() => {})}><Icon name="close" /></button>
{/snippet}

<style>
  /* At the bottom, in the middle of the page next to the sidebar. */
  .bar {
    position: fixed; bottom: 18px; left: calc(50% + 136px); translate: -50%; z-index: 6; display: flex; align-items: center; gap: 4px; width: max-content; max-width: calc(100vw - 16px); padding: 7px 9px 7px 16px;
    background: var(--bg-raised); border: 1px solid var(--line); border-radius: 13px; box-shadow: var(--shadow); animation: arrive 0.14s ease-out;
  }
  :global(.wide) .bar { left: 50%; }
  strong { margin-right: 8px; font-size: 14px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .btn { display: flex; align-items: center; gap: 7px; }
  .line { width: 1px; height: 20px; margin: 0 3px; background: var(--line); }
  @media (max-width: 760px) {
    .bar { left: 50%; bottom: calc(74px + env(safe-area-inset-bottom)); gap: 0; padding: 5px 5px 5px 13px; }
    /* As large as fits, for fingers. */
    .bar :global(.icon-btn) { flex: 0 1 auto; width: 40px; min-width: 0; height: 40px; }
    strong { margin-right: 4px; }
    .line { margin: 0 1px; }
  }
  /* Only the number, so that the buttons don't get too small. Screen readers still say all of it. */
  @media (max-width: 400px) {
    strong span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    strong { margin-right: 8px; }
  }
  @media (hover: hover) { .bar :global(.others) { display: none; } }
  /* It's in the menu as well. */
  @media (hover: none) and (max-width: 350px) { .bar :global(.priority) { display: none; } }
  @keyframes arrive { from { opacity: 0; transform: translateY(12px); } }
</style>
