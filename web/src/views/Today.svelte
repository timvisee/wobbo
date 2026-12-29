<script lang="ts">
  import { byRipeness, isGoodTime, isOverdue } from '../lib/chores'
  import { format } from '../lib/dates'
  import { updateTasks } from '../lib/actions'
  import { worthPlanning } from '../lib/plan'
  import { candidates, isPlanned, todaysTasks } from '../lib/plan.svelte'
  import { settings, updateSettings } from '../lib/settings.svelte'
  import { isWaiting, openTasks, schedule, store } from '../lib/store.svelte'
  import { COMPARE, viewOf } from '../lib/view.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Empty from '../ui/Empty.svelte'
  import GettingStarted, { begin, isStarting } from '../ui/GettingStarted.svelte'
  import Icon from '../ui/Icon.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskGroups from '../ui/TaskGroups.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let { onadd }: { onadd: () => void } = $props()

  const view = $derived(viewOf('today'))
  const all = $derived(openTasks().filter((task) => (task.due_date && task.due_date <= store.today) || isGoodTime(task, store.today)))
  const shown = $derived(view.waiting ? all : all.filter((task) => !isWaiting(task)))
  const overdue = $derived(shown.filter((task) => isOverdue(task, store.today)).sort(COMPARE[view.sort]))
  // By date is the usual way, which includes the order that was planned.
  const today = $derived(view.sort === 'date' ? todaysTasks(shown) : todaysTasks(shown).sort(COMPARE[view.sort]))
  const goodTime = $derived(shown.filter((task) => isGoodTime(task, store.today) && !today.includes(task)).sort(byRipeness(store.today)))
  const suggest = $derived(settings().plan_hint && !isPlanned() && settings().plan_later !== store.today && worthPlanning(candidates()))
  $effect(() => {
    if (all.length) begin()
  })
</script>

<div class="page">
  <header>
    <h1>Today <span class="muted small">{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</span></h1>
    <a class="icon-btn" href="/plan" title="Plan my day (g then p)" aria-label="Plan my day"><Icon name="sun" /></a>
    <ViewMenu page="today" />
  </header>
  {#if suggest}
    <p class="suggest">
      <Icon name="sun" size={20} />
      <span class="grow">Take a minute to <a href="/plan">plan your day</a></span>
      <button type="button" class="icon-btn" aria-label="Not today" title="Not today" onclick={() => updateSettings({ plan_later: store.today })}><Icon name="close" size={16} /></button>
    </p>
  {/if}
  {#if view.group !== 'date'}
    <TaskGroups tasks={[...overdue, ...today].sort(COMPARE[view.sort])} {view} />
  {:else if overdue.length}
    <div class="row heading">
      <h2 class="grow">Overdue</h2>
      <Popover class="link small">
        {#snippet button()}Reschedule all{/snippet}
        {#snippet children(close)}
          <DatePicker value={{ due_date: null, due_time: null, recurrence: null }} {close}
            onchange={(change) => updateTasks(overdue, (task) => change(schedule(task)), 'rescheduled')} />
        {/snippet}
      </Popover>
    </div>
    <TaskList tasks={overdue} showProject showWaiting={view.waiting} />
    <h2 class="heading">Today</h2>
  {/if}
  {#if view.group === 'date'}<TaskList tasks={today} showProject hideDate showWaiting={view.waiting} />{/if}
  <AddTask defaults={{ due_date: store.today }} />
  {#if goodTime.length}
    <h2 class="heading good">Good time for <span class="muted small">whenever it suits you</span></h2>
    <TaskList tasks={goodTime} showProject showWaiting={view.waiting} />
  {/if}
  <WaitingHint page="today" count={all.length - shown.length} />
  {#if !all.length && isStarting()}<GettingStarted {onadd} />
  {:else if !shown.length}<Empty icon="sun" title="You’re done for today" text="Enjoy the rest of your day, or get ahead with something from Upcoming." />{/if}
</div>

<style>
  h1 .small { font-weight: 400; margin-left: 6px; letter-spacing: 0; }
  .suggest { display: flex; align-items: center; gap: 10px; margin-bottom: 16px; padding: 5px 6px 5px 12px; border-radius: 10px; background: var(--accent-soft); }
  .suggest > :global(svg) { color: var(--accent); }
  .suggest a { font-weight: 600; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  .heading :global(.link) { padding: 4px 2px; }
  @media (hover: none) { .heading :global(.link) { margin-block: -8px; padding-block: 10px; } }
  .good .small { font-weight: 400; margin-left: 4px; }
  h2.heading { margin-top: 26px; }
</style>
