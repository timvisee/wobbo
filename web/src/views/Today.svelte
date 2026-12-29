<script lang="ts">
  import { format } from '../lib/dates'
  import { updateTasks } from '../lib/actions'
  import { isWaiting, openTasks, schedule, store } from '../lib/store.svelte'
  import { COMPARE, viewOf } from '../lib/view.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Empty from '../ui/Empty.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskGroups from '../ui/TaskGroups.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  const view = $derived(viewOf('today'))
  const all = $derived(openTasks().filter((task) => task.due_date && task.due_date <= store.today))
  const tasks = $derived((view.waiting ? all : all.filter((task) => !isWaiting(task))).toSorted(COMPARE[view.sort]))
  const overdue = $derived(tasks.filter((task) => task.due_date! < store.today))
  const today = $derived(tasks.filter((task) => task.due_date === store.today))
</script>

<div class="page">
  <header>
    <h1>Today <span class="muted small">{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</span></h1>
    <ViewMenu page="today" />
  </header>
  {#if view.group !== 'date'}
    <TaskGroups {tasks} {view} />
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
  <WaitingHint page="today" count={all.length - tasks.length} />
  {#if !tasks.length}<Empty icon="sun" title="You’re done for today" text="Enjoy the rest of your day, or get ahead with something from Upcoming." />{/if}
</div>

<style>
  h1 .small { font-weight: 400; margin-left: 6px; letter-spacing: 0; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  h2.heading { margin-top: 26px; }
</style>
