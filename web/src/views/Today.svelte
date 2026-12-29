<script lang="ts">
  import { format } from '../lib/dates'
  import { updateTasks } from '../lib/actions'
  import { worthPlanning } from '../lib/plan'
  import { candidates, isPlanned, todaysTasks } from '../lib/plan.svelte'
  import { settings, updateSettings } from '../lib/settings.svelte'
  import { byDate, openTasks, schedule, store } from '../lib/store.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Empty from '../ui/Empty.svelte'
  import Icon from '../ui/Icon.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskList from '../ui/TaskList.svelte'

  const overdue = $derived(openTasks().filter((task) => task.due_date && task.due_date < store.today).sort(byDate))
  const today = $derived(todaysTasks())
  const suggest = $derived(settings().plan_hint && !isPlanned() && settings().plan_later !== store.today && worthPlanning(candidates()))
</script>

<div class="page">
  <header>
    <h1>Today <span class="muted small">{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</span></h1>
    <a class="icon-btn" href="/plan" title="Plan my day (g then p)" aria-label="Plan my day"><Icon name="sun" /></a>
  </header>
  {#if suggest}
    <p class="suggest">
      <Icon name="sun" size={20} />
      <span class="grow">Take a minute to <a href="/plan">plan your day</a></span>
      <button type="button" class="icon-btn" aria-label="Not today" title="Not today" onclick={() => updateSettings({ plan_later: store.today })}><Icon name="close" size={16} /></button>
    </p>
  {/if}
  {#if overdue.length}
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
    <TaskList tasks={overdue} showProject />
    <h2 class="heading">Today</h2>
  {/if}
  <TaskList tasks={today} showProject hideDate />
  <AddTask defaults={{ due_date: store.today }} />
  {#if !overdue.length && !today.length}<Empty icon="sun" title="You’re done for today" text="Enjoy the rest of your day, or get ahead with something from Upcoming." />{/if}
</div>

<style>
  h1 .small { font-weight: 400; margin-left: 6px; letter-spacing: 0; }
  .suggest { display: flex; align-items: center; gap: 10px; margin-bottom: 16px; padding: 5px 6px 5px 12px; border-radius: 10px; background: var(--accent-soft); }
  .suggest > :global(svg) { color: var(--accent); }
  .suggest a { font-weight: 600; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  h2.heading { margin-top: 26px; }
</style>
