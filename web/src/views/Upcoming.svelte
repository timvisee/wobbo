<script lang="ts">
  import { isFlexible, isOverdue } from '../lib/chores'
  import { updateTask } from '../lib/actions'
  import { addDays, format, formatDate, weekday } from '../lib/dates'
  import { settings } from '../lib/settings.svelte'
  import { byDate, isWaiting, openTasks, store, task } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import { COMPARE, viewOf } from '../lib/view.svelte'
  import Icon from '../ui/Icon.svelte'
  import TaskEditor from '../ui/TaskEditor.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let count = $state(14)
  /** The day that a task is being added to. */
  let adding = $state<string>()
  const days = $derived(Array.from({ length: count }, (_, i) => addDays(store.today, i)))
  const view = $derived(viewOf('upcoming'))
  const all = $derived(openTasks().filter((task) => task.due_date).sort(byDate))
  const dated = $derived((view.waiting ? all : all.filter((task) => !isWaiting(task))).toSorted(COMPARE[view.sort]))
  /** Flexible tasks move along with today until they're done. */
  const dayOf = (task: Task) => (isFlexible(task) && task.due_date! < store.today ? store.today : task.due_date!)
  const byDay = $derived.by(() => {
    const groups: Record<string, Task[]> = {}
    for (const task of dated) {
      (groups[dayOf(task)] ??= []).push(task)
    }
    return groups
  })
  const overdue = $derived(dated.filter((task) => isOverdue(task, store.today)))
  const later = $derived(dated.filter((task) => task.due_date! > days.at(-1)!).length)

  function move(id: string, due_date: string) {
    const moved = task(id)
    if (moved && !(moved.due_date && dayOf(moved) === due_date)) updateTask(moved, { due_date })
  }
  const jump = (day: string) => document.getElementById(day)?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
  function stopAdding(day: string) {
    adding = undefined
    document.getElementById(day)?.querySelector<HTMLElement>('.day button')?.focus({ preventScroll: true })
  }
</script>

<div class="page">
  <header><h1>Upcoming</h1><ViewMenu page="upcoming" /></header>
  <div class="strip" role="group" aria-label="Go to day">
    {#each days.slice(0, 14) as day (day)}
      <button type="button" class={{ today: day === store.today, weekend: weekday(day) > 4 }} aria-label={format(day, { dateStyle: 'full' })} onclick={() => jump(day)}>
        <span>{format(day, { weekday: 'short' })}</span>
        <strong>{Number(day.slice(8))}</strong>
        <i class={{ busy: byDay[day] }}></i>
      </button>
    {/each}
  </div>
  {#if overdue.length}
    <section>
      <div class="day"><h2 class="late">Overdue</h2></div>
      <TaskList tasks={overdue} showProject showWaiting={view.waiting} ondrop={() => {}} />
    </section>
  {/if}
  {#each days as day, i (day)}
    <section id={day} class={{ week: i > 0 && weekday(day) === settings().week_start, free: !byDay[day] && adding !== day }}>
      <div class="day">
        <h2>
          {i < 2 ? formatDate(day, store.today) : format(day, { weekday: 'long' })}
          <span class="muted">{format(day, i < 2 ? { weekday: 'long', day: 'numeric', month: 'short' } : { day: 'numeric', month: 'short' })}</span>
        </h2>
        <button type="button" class="icon-btn" title="Add task" aria-label="Add task on {format(day, { dateStyle: 'full' })}" onclick={() => (adding = day)}><Icon name="plus" /></button>
      </div>
      <TaskList tasks={byDay[day] ?? []} showProject hideDate showWaiting={view.waiting} ondrop={(_, id) => move(id, day)} />
      {#if adding === day}<TaskEditor defaults={{ due_date: day }} onclose={() => stopAdding(day)} />{/if}
    </section>
  {/each}
  <button type="button" class="btn" onclick={() => (count += 14)}>
    Show two more weeks{later ? ` (${later} later)` : ''}
  </button>
  <div><WaitingHint page="upcoming" count={all.length - dated.length} /></div>
</div>

<style>
  .strip { position: sticky; top: 0; z-index: 3; display: grid; grid-template-columns: repeat(14, 1fr); gap: 2px; margin: 0 -6px 14px; padding: 6px 0; background: var(--bg); border-bottom: 1px solid var(--line); }
  .strip button { display: grid; justify-items: center; padding: 4px 0 6px; border-radius: 9px; font-size: 12px; line-height: 1.3; }
  .strip button:hover { background: var(--bg-hover); }
  .strip span, .strip .weekend { color: var(--muted); }
  .strip strong { font-size: 15px; }
  .strip .today strong { color: var(--accent); }
  .strip i { width: 5px; height: 5px; margin-top: 2px; border-radius: 50%; }
  .strip .busy { background: var(--accent); }
  section { margin-bottom: 16px; scroll-margin-top: 78px; }
  .free { margin-bottom: 0; }
  .free h2 { font-weight: 500; color: var(--muted); }
  .day { display: flex; align-items: center; justify-content: space-between; padding: 3px 2px; border-bottom: 1px solid var(--line); }
  h2 span { font-weight: 400; margin-left: 4px; font-size: 13.5px; }
  .late { padding: 4px 0; }
  .week { border-top: 2px solid var(--line); padding-top: 10px; margin-top: 18px; }
  @media (max-width: 760px) {
    .strip { grid-template-columns: repeat(14, 46px); overflow-x: auto; margin: 0 -16px 14px; padding: 6px 10px; scrollbar-width: none; }
  }
</style>
