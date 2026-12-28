<script lang="ts">
  import { addDays, format, formatDate, weekday } from '../lib/dates'
  import { updateTask } from '../lib/actions'
  import { byDate, openTasks, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import TaskList from '../ui/TaskList.svelte'

  let count = $state(14)
  const days = $derived(Array.from({ length: count }, (_, i) => addDays(store.today, i)))
  const byDay = $derived.by(() => {
    const groups: Record<string, Task[]> = {}
    for (const task of openTasks().sort(byDate)) if (task.due_date) (groups[task.due_date] ??= []).push(task)
    return groups
  })
  const overdue = $derived(openTasks().filter((task) => task.due_date && task.due_date < store.today).sort(byDate))
  const later = $derived(openTasks().filter((task) => task.due_date && task.due_date > days.at(-1)!).length)

  function move(id: string, due_date: string) {
    const task = store.tasks.find((task) => task.id === id)
    if (task && task.due_date !== due_date) updateTask(task, { due_date })
  }
</script>

<div class="page">
  <header><h1>Upcoming</h1></header>
  {#if overdue.length}
    <section>
      <h2>Overdue</h2>
      <TaskList tasks={overdue} showProject ondrop={() => {}} />
    </section>
  {/if}
  {#each days as day, i (day)}
    <section>
      <h2 class={{ week: i > 0 && weekday(day) === 0 }}>
        {format(day, { day: 'numeric', month: 'short' })}
        <span class="muted">{i < 2 ? `${formatDate(day, store.today)}, ` : ''}{format(day, { weekday: 'long' })}</span>
      </h2>
      <TaskList tasks={byDay[day] ?? []} showProject hideDate ondrop={(_, id) => move(id, day)} />
      <AddTask defaults={{ due_date: day }} />
    </section>
  {/each}
  <button type="button" class="btn" onclick={() => (count += 14)}>
    Show two more weeks{later ? ` (${later} later)` : ''}
  </button>
</div>

<style>
  section { margin-bottom: 18px; }
  h2 { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  h2 span { font-weight: 400; margin-left: 4px; }
  .week { border-top: 2px solid var(--line); padding-top: 14px; }
</style>
