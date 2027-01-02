<script lang="ts">
  // Completed tasks, to bring back, open or delete.
  import { nameOf } from '../lib/prose'
  import { deleteTasks, reopenTask } from '../lib/actions'
  import { givesFocusBack } from '../lib/focus'
  import { openTask } from '../lib/router.svelte'
  import { clearSelection, completedRow, isChoosing, isSelectedCompleted, selectCompletedRange, toggleCompleted } from '../lib/selection.svelte'
  import { project } from '../lib/store.svelte'
  import { priorityColor } from '../lib/theme.svelte'
  import type { Task } from '../lib/types'
  import Icon from './Icon.svelte'

  interface Props {
    tasks: Task[]
    showProject?: boolean
    /** Show this many at first. */
    most?: number
    /** Below tasks that look like cards. */
    card?: boolean
  }
  let { tasks, showProject = false, most = Infinity, card = false }: Props = $props()
  let more = $state(0)
  const shown = $derived(tasks.slice(0, most + more))

  // Like open tasks, see TaskItem.svelte.
  const selects = (event: MouseEvent) => event.button === 0 && (event.ctrlKey || event.metaKey || event.shiftKey || isChoosing())
  function onmousedowncapture(event: MouseEvent) {
    // Don't select text.
    if (selects(event)) event.preventDefault()
  }
  function onclickcapture(event: MouseEvent, task: Task) {
    if (!selects(event)) return
    event.preventDefault()
    event.stopPropagation()
    const from = document.activeElement?.closest<HTMLElement>('[data-completed]')?.dataset.completed
    if (event.shiftKey) selectCompletedRange(task.id, { from, add: event.ctrlKey || event.metaKey })
    else toggleCompleted(task)
    ;(event.currentTarget as Element).querySelector<HTMLElement>('[data-open]')?.focus({ preventScroll: true })
  }
</script>

<ul class={{ card, choosing: isChoosing() }}>
  {#each shown as task (task.id)}
    {const selected = $derived(isSelectedCompleted(task.id))}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
    <li class={['row', { selected }]} data-completed={task.id} {@attach completedRow(task)} {@attach givesFocusBack} {onmousedowncapture} onclickcapture={(event) => onclickcapture(event, task)}>
      <button type="button" class="reopen" style:--color={priorityColor(task.priority)} title={isChoosing() ? 'Select' : 'Reopen'} aria-label="{isChoosing() ? 'Select' : 'Reopen'} {nameOf(task)}" aria-pressed={isChoosing() ? selected : undefined} onclick={() => { reopenTask($state.snapshot(task), $state.snapshot(tasks)) }}><Icon name="check" size={12} /></button>
      <button type="button" class="open grow muted" data-open onclick={() => { clearSelection(); openTask(task.id) }}>{#if selected}<span class="visually-hidden">Selected:</span> {/if}{nameOf(task)}</button>
      {#if showProject}<span class="muted small truncate where">{project(task.project_id)?.name}</span>{/if}
      <button type="button" class="icon-btn delete" title="Delete" aria-label="Delete {nameOf(task)}" onclick={() => { deleteTasks([$state.snapshot(task)]) }}><Icon name="trash" size={16} /></button>
    </li>
  {/each}
</ul>
{#if tasks.length > shown.length}<button type="button" class="link small more" onclick={() => (more += 50)}>{tasks.length - shown.length} more completed</button>{/if}

<style>
  .delete { margin: -5px 0; color: var(--muted); }
  @media (hover: hover) { .delete { opacity: 0; pointer-events: none; } li:hover .delete, .delete:focus-visible { opacity: 1; pointer-events: auto; } }
  /* As wide as other tasks, with the circles and text below each other. */
  ul { --side: 8px; margin: 0 -6px; }
  ul.card { --side: 11px; margin: 0; }
  li { gap: 10px; position: relative; padding: 7px var(--side); }
  li:not(:last-child)::after { content: ''; position: absolute; inset: auto var(--side) 0; border-bottom: 1px solid var(--line-soft); }
  .reopen { position: relative; flex: none; display: grid; place-items: center; width: 17px; height: 17px; margin: 0 1px; border-radius: 50%; background: var(--color); color: var(--bg); }
  .reopen::after { content: ''; position: absolute; inset: -10px; }
  .reopen:hover { background: var(--accent); }
  /* Instead of a circle that is checked already, until it is selected. */
  .choosing .reopen { border-radius: 5px; background: none; color: transparent; box-shadow: inset 0 0 0 1.5px var(--color); }
  .choosing .selected .reopen { background: var(--accent); color: var(--on-accent); box-shadow: none; }
  .choosing li { cursor: pointer; }
  .choosing .delete { visibility: hidden; }
  li.selected { border-radius: 8px; background: color-mix(in srgb, var(--accent) 14%, var(--bg)); }
  li:has([data-open]:focus-visible) { border-radius: 8px; outline: 2px solid var(--accent); outline-offset: -2px; }
  [data-open]:focus-visible { outline: none; }
  .open:hover { color: var(--text); }
  .grow { overflow-wrap: anywhere; }
  .where { flex: none; max-width: 35%; }
  .more { padding: 8px 2px; }
</style>
