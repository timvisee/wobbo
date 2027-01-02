<script lang="ts">
  import { isFlexible, isOverdue } from '../lib/chores'
  import { updateTasks } from '../lib/actions'
  import { addDays, format, formatDate, weekday } from '../lib/dates'
  import { clearSelection, targetsOf } from '../lib/selection.svelte'
  import { offerUnfinished } from '../lib/unfinished'
  import { settings } from '../lib/settings.svelte'
  import { isWaiting, openTasks, sorted, store, task } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import { COMPARE, forPage, viewOf } from '../lib/view.svelte'
  import FewTasks from '../ui/FewTasks.svelte'
  import Icon from '../ui/Icon.svelte'
  import Overdue from '../ui/Overdue.svelte'
  import TaskEditor from '../ui/TaskEditor.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let count = $state(14)
  /** The day that a task is being added to. */
  let adding = $state<string>()
  const days = $derived(Array.from({ length: count }, (_, i) => addDays(store.today, i)))
  const view = $derived(viewOf('upcoming'))
  const everyones = $derived(openTasks().filter((task) => task.due_date))
  const all = $derived(forPage('upcoming', everyones))
  const dated = $derived(sorted(view.waiting ? all : all.filter((task) => !isWaiting(task)), COMPARE[view.sort]))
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
  const later = $derived(dated.filter((task) => task.due_date! > days.at(-1)!))

  function move(id: string, due_date: string) {
    const moved = task(id)
    if (!moved) return
    // The rest of the selection comes along.
    const all = targetsOf(moved).filter((each) => !(each.due_date && dayOf(each) === due_date))
    if (targetsOf(moved).length > 1) {
      if (all.length) updateTasks(all, () => ({ due_date }), 'rescheduled')
      clearSelection()
    } else if (all.length) updateTasks(all, () => ({ due_date }), 'rescheduled')
  }

  // The strip shows which day is being looked at.
  let current = $state('')
  let strip: HTMLElement
  /** Days that are just below the strip. */
  const near = new Set<string>()
  const inView = (section: HTMLElement) => {
    const { id } = section
    const update = (visible: boolean) => {
      if (visible) near.add(id)
      else near.delete(id)
      current = [...near].sort()[0] ?? ''
    }
    const observer = new IntersectionObserver((entries) => update(entries.at(-1)!.isIntersecting), { root: section.closest('main'), rootMargin: '-84px 0px -80% 0px' })
    observer.observe(section)
    return () => {
      observer.disconnect()
      near.delete(id)
    }
  }
  $effect(() => {
    // On a phone the strip itself scrolls. Not `scrollIntoView`, which would move the page too.
    const button = strip.querySelector<HTMLElement>(`[data-day="${current}"]`)
    if (button) strip.scrollTo({ left: button.offsetLeft - (strip.clientWidth - button.offsetWidth) / 2 })
  })
  function jump(day: string) {
    const section = document.getElementById(day)
    section?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
    // To go on with the tasks of that day.
    section?.querySelector('h2')?.focus({ preventScroll: true })
  }
  function stopAdding(day: string) {
    adding = undefined
    document.getElementById(day)?.querySelector<HTMLElement>('.day button')?.focus({ preventScroll: true })
  }
</script>

<div class="page">
  <header><h1>Upcoming</h1><ViewMenu page="upcoming" /></header>
  <div class="strip" bind:this={strip} role="group" aria-label="Go to day">
    {#each days.slice(0, 14) as day (day)}
      {const amount = $derived(byDay[day]?.length ?? 0)}
      <button type="button" data-day={day} class={{ today: day === store.today, weekend: weekday(day) > 4, current: day === current }}
        aria-current={day === current ? 'date' : undefined} aria-label={format(day, { dateStyle: 'full' })} title={amount ? `${amount} ${amount === 1 ? 'task' : 'tasks'}` : 'Nothing yet'} onclick={() => jump(day)}>
        <span>{format(day, { weekday: 'short' })}</span>
        <strong>{Number(day.slice(8))}</strong>
        <span class="dots">{#each { length: amount > 5 ? 3 : amount > 2 ? 2 : Math.min(amount, 1) }}<i></i>{/each}</span>
      </button>
    {/each}
  </div>
  {#if overdue.length}
    <section>
      <Overdue tasks={overdue} showWaiting={view.waiting} ondrop={() => {}} />
    </section>
  {/if}
  {#each days as day, i (day)}
    <section id={day} {@attach inView} class={{ week: i > 0 && weekday(day) === settings().week_start, free: !byDay[day] && adding !== day }}>
      <div class="day">
        <h2 tabindex="-1">
          {i < 2 ? formatDate(day, store.today) : format(day, { weekday: 'long' })}
          <span class="muted">{format(day, i < 2 ? { weekday: 'long', day: 'numeric', month: 'short' } : { day: 'numeric', month: 'short' })}</span>
        </h2>
        <button type="button" class="icon-btn" title="Add task" aria-label="Add task on {format(day, { dateStyle: 'full' })}" onclick={() => (adding = day)}><Icon name="plus" /></button>
      </div>
      <FewTasks tasks={byDay[day] ?? []} most={10} showProject hideDate showWaiting={view.waiting} ondrop={(_, id) => move(id, day)} />
      {#if adding === day}<TaskEditor defaults={{ due_date: day }} onclose={() => stopAdding(day)} onunfinished={offerUnfinished} />{/if}
    </section>
  {/each}
  <button type="button" class="btn" onclick={() => (count += 14)}>Show two more weeks</button>
  {#if later.length}
    <section class="after">
      <div class="day"><h2>Later <span class="muted">{later.length}</span></h2></div>
      <FewTasks tasks={later} showProject showWaiting={view.waiting} ondrop={() => {}} />
    </section>
  {/if}
  <div><WaitingHint page="upcoming" count={all.length - dated.length} others={everyones.length - all.length} /></div>
</div>

<style>
  .strip { position: sticky; top: 0; z-index: 3; display: grid; grid-template-columns: repeat(14, 1fr); gap: 2px; margin: 0 -6px 14px; padding: 6px 0; background: var(--bg); border-bottom: 1px solid var(--line); }
  .strip button { display: grid; justify-items: center; padding: 4px 0 6px; border-radius: 9px; font-size: 12px; line-height: 1.3; }
  .strip button:hover { background: var(--bg-hover); }
  .strip span, .strip .weekend { color: var(--muted); }
  .strip strong { font-size: 15px; }
  .strip .today strong { color: var(--accent); }
  .strip .current { background: var(--accent-soft); }
  .dots { display: flex; gap: 2px; height: 5px; margin-top: 2px; }
  .dots i { width: 5px; height: 5px; border-radius: 50%; background: var(--accent); }
  /* Not below the days. */
  :global(main:has(> .page > .strip)) { scroll-padding-top: 78px; }
  h2:focus { outline: none; }
  section { margin-bottom: 16px; }
  .free { margin-bottom: 0; }
  .free h2 { font-weight: 500; color: var(--muted); }
  .day { display: flex; align-items: center; justify-content: space-between; padding: 3px 2px; border-bottom: 1px solid var(--line); }
  h2 span { font-weight: 400; margin-left: 4px; font-size: 13.5px; }
  .after { margin-top: 26px; }
  .after .day { padding: 7px 2px; }
  .week { border-top: 2px solid var(--line); padding-top: 10px; margin-top: 18px; }
  @media (max-width: 760px) {
    .strip { grid-template-columns: repeat(14, 46px); overflow-x: auto; margin: 0 -16px 14px; padding: 6px 10px; scrollbar-width: none; }
  }
</style>
