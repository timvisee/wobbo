<script lang="ts">
  // What had to be done before today, with a quick way to give all of it another day.
  import { resumeKeys } from '../lib/keys'
  import { updateTasks } from '../lib/actions'
  import { schedule, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import { isForOther } from '../lib/views'
  import DatePicker from './DatePicker.svelte'
  import FewTasks from './FewTasks.svelte'
  import Popover from './Popover.svelte'

  let { tasks, showWaiting, ondrop }: { tasks: Task[]; showWaiting?: boolean; ondrop?: () => void } = $props()

  const mine = $derived(tasks.filter((task) => !isForOther(task, store.user?.id)))
  /** Others planned theirs, so leave those alone unless there is nothing else. */
  const moving = $derived(mine.length ? mine : tasks)
  const whose = $derived(!mine.length ? 'theirs ' : mine.length < tasks.length ? 'yours ' : '')
  function moveToToday(event: MouseEvent) {
    // The second click of a double click would move what is left, which is of others.
    if (event.detail > 1) return
    updateTasks(moving, () => ({ due_date: store.today }), 'moved to today')
    void resumeKeys()
  }
</script>

<div class="row heading">
  <h2 class="grow">Overdue <span class="muted small">{tasks.length}</span></h2>
  <button type="button" class="link small" onclick={moveToToday}>Move {whose}to today</button>
  <Popover class="link small">
    {#snippet button()}Other day{/snippet}
    {#snippet children(close)}
      {#if whose}<p class="small muted">{mine.length ? `Only for ${mine.length === 1 ? 'the one that is' : `the ${mine.length} that are`} yours.` : 'These are assigned to others.'}</p>{/if}
      <DatePicker value={{ due_date: null, due_time: null, recurrence: null }} {close}
        onchange={(change) => updateTasks(moving, (task) => change(schedule(task)), 'rescheduled')} />
    {/snippet}
  </Popover>
</div>
<FewTasks {tasks} showProject {showWaiting} {ondrop} />

<style>
  .heading { gap: 16px; padding: 6px 2px; border-bottom: 1px solid var(--line); }
  p { padding: 10px 14px 0; }
  h2 .small { font-weight: 400; margin-left: 3px; }
  .heading :global(.link) { padding: 4px 2px; }
  @media (hover: none) { .heading :global(.link) { margin-block: -8px; padding-block: 10px; } }
</style>
