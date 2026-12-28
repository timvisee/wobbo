<script lang="ts">
  import { format } from '../lib/dates'
  import { updateTask } from '../lib/actions'
  import { byDate, openTasks, store } from '../lib/store.svelte'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Empty from '../ui/Empty.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskList from '../ui/TaskList.svelte'

  const tasks = $derived(openTasks().filter((task) => task.due_date && task.due_date <= store.today).sort(byDate))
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
            onchange={({ due_date }) => { if (due_date) for (const task of overdue) updateTask(task, { due_date }) }} />
        {/snippet}
      </Popover>
    </div>
    <TaskList tasks={overdue} showProject />
    <h2 class="heading">Today</h2>
  {/if}
  <TaskList tasks={today} showProject hideDate />
  <AddTask defaults={{ due_date: store.today }} />
  {#if !tasks.length}<Empty icon="sun" title="You’re done for today" text="Enjoy the rest of your day, or get ahead with something from Upcoming." />{/if}
</div>

<style>
  h1 .small { font-weight: 400; margin-left: 6px; letter-spacing: 0; }
  .heading { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  h2.heading { margin-top: 26px; }
</style>
