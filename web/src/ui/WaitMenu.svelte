<script lang="ts">
  // Pick what tasks wait for: a day, another task, or both.
  import { nameOf } from '../lib/prose'
  import { onDestroy } from 'svelte'
  import { waitTasks } from '../lib/actions'
  import { addDays, addMonths, format, formatDate, weekday } from '../lib/dates'
  import { fold } from '../lib/fold'
  import { parse } from '../lib/quickadd'
  import { blockerOf, project, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import { search, waitOptions } from '../lib/suggest'
  import Icon, { type IconName } from './Icon.svelte'

  let { tasks, close }: { tasks: Task[]; close: () => void } = $props()

  let menu = $state<HTMLElement>()
  let text = $state('')
  const { today } = store
  const typed = $derived(parse(text, { today }))
  const single = $derived(tasks.length === 1 ? tasks[0] : undefined)
  const other = $derived(single && blockerOf(single))
  const until = $derived((single?.wait_until ?? '') > today ? single!.wait_until! : undefined)

  const dates = $derived<[string, string, IconName][]>(
    typed.due_date && typed.due_date > today && !typed.content
      ? [[formatDate(typed.due_date, today), typed.due_date, 'calendar']]
      : ([
          ['Tomorrow', addDays(today, 1), 'tomorrow'],
          ['Weekend', addDays(today, 7 - ((weekday(today) + 2) % 7)), 'weekend'],
          ['Next week', addDays(today, 7 - weekday(today)), 'week'],
          ['Next month', addMonths(`${today.slice(0, 8)}01`, 1), 'calendar'],
        ] as [string, string, IconName][]).filter(([name, date], i, all) => fold(name).includes(fold(text.trim())) && all.findIndex((each) => each[1] === date) === i).sort((a, b) => a[1].localeCompare(b[1])),
  )
  const options = $derived(single ? waitOptions(single.project_id, single.id) : [])
  const found = $derived(single ? search(options, text, single.project_id) : { tasks: [], more: 0 })
  const others = $derived(found.tasks.filter(({ id }) => id !== single?.waits_for))

  let picked = false
  /** Clicking something else here, so not on the date that was typed. */
  let pressing = false
  /** A date that was typed before that. It still counts when nothing else is chosen. */
  let skipped = ''
  onDestroy(() => {
    if (picked || !skipped) return
    const [chosen, wait_until] = [tasks, skipped]
    queueMicrotask(() => waitTasks(chosen, { wait_until }))
  })
  function pick(input: Partial<Pick<Task, 'wait_until' | 'waits_for'>>) {
    // Closing moves the focus away from the date, which also picks.
    if (picked) return
    picked = true
    // That can also undo the selection.
    const chosen = tasks
    close()
    waitTasks(chosen, input)
  }
  function first() {
    if (dates.length) pick({ wait_until: dates[0][1] })
    else if (others.length) pick({ waits_for: others[0].id })
  }
</script>

<svelte:window onpointerup={() => (pressing = false)} onpointercancel={() => (pressing = false)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu" bind:this={menu} onpointerdown={() => (pressing = true)} onkeydown={({ key }) => { if (key === 'Escape') skipped = '' }}>
  <p class="small muted intro">{tasks.length > 1 ? `Hide ${tasks.length} tasks` : 'Hide this task'} until…</p>
  {#if until || other !== undefined}
    {#if until}<button type="button" onclick={() => pick({ wait_until: null })} aria-label="Stop waiting until {formatDate(until, today)}"><Icon name="wait" size={16} /><span class="grow truncate">{formatDate(until, today)}</span><span class="end"><Icon name="close" size={15} /></span></button>{/if}
    {#if other !== undefined}<button type="button" onclick={() => pick({ waits_for: null })} aria-label="Stop waiting for {other ? nameOf(other) : 'a task in another project'}"><Icon name="wait" size={16} /><span class="grow truncate">{other ? `“${nameOf(other)}”` : 'A task in another project'} is done</span><span class="end"><Icon name="close" size={15} /></span></button>{/if}
    <hr />
  {/if}
  <input class="field" data-autofocus placeholder={single ? 'Type a date or find a task' : 'Type a date'} aria-label={single ? 'Type a date or find a task' : 'Type a date'} bind:value={text}
    onkeydown={(event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); if (text.trim()) first() } }}
    {@attach (element) => { if (!matchMedia('(hover: none)').matches) element.focus({ preventScroll: true }) }} />
  <div class="options">
    {#each dates as [name, date, icon] (date)}
      <button type="button" onclick={() => pick({ wait_until: date })}><Icon name={icon} size={16} />{name}<span class="when muted small">{format(date, { weekday: 'short', day: 'numeric', month: 'short' })}</span></button>
    {/each}
    {#if others.length}
      {#if dates.length}<hr />{/if}
      <p class="small muted intro">This other task is done</p>
      {#each others as task (task.id)}
        <button type="button" onclick={() => pick({ waits_for: task.id })}><Icon name="done" size={16} /><span class="grow truncate">{nameOf(task)}</span>{#if task.project_id !== single!.project_id}<span class="small muted place truncate">{project(task.project_id)?.name}</span>{/if}</button>
      {/each}
      {#if found.more}<p class="small muted intro">And {found.more} more. Type to find them.</p>{/if}
    {/if}
    {#if !dates.length && !others.length}<p class="small muted intro">Nothing found. Try “friday” or “in 2 weeks”.</p>{/if}
  </div>
  <label class="date small muted">Another day
    <input class="field" type="date" min={addDays(today, 1)} value={until ?? ''}
      onkeydown={(event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); if (event.currentTarget.value > today) pick({ wait_until: event.currentTarget.value }) } }}
      onblur={(event) => { const { value } = event.currentTarget; const valid = value > today && value !== until; if (pressing || menu?.contains(event.relatedTarget as Node | null)) return void (skipped = valid ? value : ''); if (valid) pick({ wait_until: value }) }} />
  </label>
</div>

<style>
  .menu { width: 272px; }
  .intro { padding: 4px 9px 5px; }
  .field { margin-bottom: 4px; }
  .options { max-height: 264px; overflow: auto; }
  .place { flex: none; max-width: 90px; }
  .when { margin-left: auto; white-space: nowrap; }
  .date { display: flex; align-items: center; gap: 10px; padding: 6px 4px 2px 9px; border-top: 1px solid var(--line); white-space: nowrap; }
  .date .field { margin: 0; padding: 5px 8px; }
</style>
