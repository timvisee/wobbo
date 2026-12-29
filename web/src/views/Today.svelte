<script lang="ts">
  import { byRipeness, isFlexible, isGoodTime } from '../lib/chores'
  import { format } from '../lib/dates'
  import { updateTasks } from '../lib/actions'
  import { byDate, openTasks, schedule, store } from '../lib/store.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Empty from '../ui/Empty.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskList from '../ui/TaskList.svelte'

  const tasks = $derived(openTasks().filter((task) => task.due_date && task.due_date <= store.today && !isFlexible(task)).sort(byDate))
  const goodTime = $derived(openTasks().filter((task) => isGoodTime(task, store.today)).sort(byRipeness(store.today)))
  const overdue = $derived(tasks.filter((task) => task.due_date! < store.today))
  const today = $derived(tasks.filter((task) => task.due_date === store.today))
</script>

<div class="page">
  <header>
    <h1>Today <span class="muted small">{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</span></h1>
  </header>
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
  {#if goodTime.length}
    <h2 class="heading good">Good time for <span class="muted small">whenever it suits you</span></h2>
    <TaskList tasks={goodTime} showProject />
  {/if}
  {#if !tasks.length && !goodTime.length}<Empty icon="sun" title="You’re done for today" text="Enjoy the rest of your day, or get ahead with something from Upcoming." />{/if}
</div>

<style>
  h1 .small { font-weight: 400; margin-left: 6px; letter-spacing: 0; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  .good .small { font-weight: 400; margin-left: 4px; }
  h2.heading { margin-top: 26px; }
</style>
