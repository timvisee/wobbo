<script lang="ts">
  import { byRipeness, isGoodTime, isOverdue } from '../lib/chores'
  import { format } from '../lib/dates'
  import { worthPlanning } from '../lib/plan'
  import { candidates, isPlanned, todaysTasks } from '../lib/plan.svelte'
  import { settings, updateSettings, uses } from '../lib/settings.svelte'
  import { availableTasks, byDate, isWaiting, openTasks, store } from '../lib/store.svelte'
  import { COMPARE, forPage, viewOf } from '../lib/view.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DayDone from '../ui/DayDone.svelte'
  import GettingStarted, { begin, hasBegun, isStarting } from '../ui/GettingStarted.svelte'
  import Icon from '../ui/Icon.svelte'
  import Overdue from '../ui/Overdue.svelte'
  import TaskGroups from '../ui/TaskGroups.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import { hint } from '../lib/shortcuts.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let { onadd }: { onadd: () => void } = $props()

  const view = $derived(viewOf('today'))
  const everyones = $derived(openTasks().filter((task) => (task.due_date && task.due_date <= store.today) || isGoodTime(task, store.today)))
  const all = $derived(forPage('today', everyones))
  const shown = $derived(view.waiting ? all : all.filter((task) => !isWaiting(task)))
  const overdue = $derived(shown.filter((task) => isOverdue(task, store.today)).sort(COMPARE[view.sort]))
  // By date is the usual way, which includes the order that was planned.
  const today = $derived(view.sort === 'date' ? todaysTasks(shown) : todaysTasks(shown).sort(COMPARE[view.sort]))
  const goodTime = $derived(shown.filter((task) => isGoodTime(task, store.today) && !today.includes(task)).sort(byRipeness(store.today)))
  /** The first day after today that has something, for when today is done. */
  const next = $derived.by(() => {
    if (shown.length) return []
    const ahead = forPage('today', availableTasks()).filter((task) => task.due_date! > store.today && !isGoodTime(task, store.today)).sort(byDate)
    return ahead.filter(({ due_date }) => due_date === ahead[0].due_date)
  })
  const suggest = $derived(uses('plan') && settings().plan_hint && !isPlanned() && settings().plan_later !== store.today && worthPlanning(candidates()))
  $effect(() => {
    if (all.length) begin()
  })
</script>

<div class="page">
  <header>
    <h1>Today <span class="muted small">{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</span></h1>
    {#if uses('plan')}<a class="icon-btn" href="/plan" title={hint('Plan my day', 'g then p')} aria-label="Plan my day"><Icon name="sun" /></a>{/if}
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
    <Overdue tasks={overdue} showWaiting={view.waiting} />
    <h2 class="heading">Today</h2>
  {/if}
  {#if view.group === 'date'}<TaskList tasks={today} showProject hideDate showWaiting={view.waiting} />{/if}
  <AddTask defaults={{ due_date: store.today }} />
  {#if goodTime.length}
    <h2 class="heading good">Good time for <span class="muted small">whenever it suits you</span></h2>
    <TaskList tasks={goodTime} showProject showWaiting={view.waiting} />
  {/if}
  <WaitingHint page="today" count={all.length - shown.length} others={everyones.length - all.length} />
  {#if all.length || !isStarting() || hasBegun()}<DayDone finished={!shown.length} {next} />{/if}
  {#if isStarting()}<GettingStarted {onadd} />{/if}
</div>

<style>
  h1 { display: flex; flex-wrap: wrap; align-items: baseline; column-gap: 12px; }
  h1 .small { font-weight: 400; letter-spacing: 0; }
  .suggest { display: flex; align-items: center; gap: 10px; margin-bottom: 16px; padding: 5px 6px 5px 12px; border-radius: 10px; background: var(--accent-soft); }
  .suggest > :global(svg) { color: var(--accent); }
  .suggest a { font-weight: 600; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  .good .small { font-weight: 400; margin-left: 4px; }
  h2.heading { margin-top: 26px; }
</style>
