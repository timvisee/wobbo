<script lang="ts">
  import { nameOf } from '../lib/prose'
  import { onDestroy, tick } from 'svelte'
  import { isLost, toContent } from '../lib/focus'
  import { isFresh } from '../lib/fresh.svelte'
  import { isOverdue } from '../lib/chores'
  import { describeRule, formatSchedule } from '../lib/dates'
  import { isPressed } from '../lib/pressed'
  import { priorityColor } from '../lib/theme.svelte'
  import Inline from '../ui/Inline.svelte'
  import Icon from '../ui/Icon.svelte'
  import { hasLink } from '../lib/prose'
  import Linkify from '../ui/Linkify.svelte'
  import Self from './Row.svelte'
  import type { GuestTask, View } from './changes'

  interface Props {
    task: GuestTask
    /** All of them, to find subtasks. */
    tasks: GuestTask[]
    can: View['can']
    today: string
    ontoggle: (task: GuestTask) => void
    /** Shows more about it, or lets the guest change it. */
    onopen: (task: GuestTask) => void
    ondelete?: (task: GuestTask) => void
  }
  let { task, tasks, can, today, ontoggle, onopen, ondelete }: Props = $props()

  const done = $derived(task.completed_at !== null)
  const children = $derived(tasks.filter(({ parent_id }) => parent_id === task.id))
  const urgency = $derived(done || !task.due_date || task.due_date > today ? '' : isOverdue(task, today) ? 'overdue' : task.due_date < today ? '' : 'today')
  // Checking off shows for a moment before the task moves away. It's never lost
  // when the page closes in the meantime.
  let checking = $state(false)
  let circle = $state<HTMLElement>()
  let timer: ReturnType<typeof setTimeout> | undefined
  let target: GuestTask | undefined
  function finish() {
    clearTimeout(timer)
    const checked = target
    target = undefined
    checking = false
    if (!checked) return
    moveAway(checked)
  }
  /** That goes along with the focus, so continue with the next one. */
  function moveAway(checked: GuestTask) {
    const checks = document.activeElement === circle ? [...document.querySelectorAll<HTMLElement>('main .check')] : []
    ontoggle(checked)
    if (!checks.length) return
    const next = checks[checks.indexOf(circle!) + 1]
    void tick().then(() => {
      if (!isLost()) return
      next?.focus({ preventScroll: true })
      if (isLost()) toContent()
    })
  }
  /** Moves the others, so not while one of those is being clicked. */
  function settle() {
    if (isPressed()) timer = setTimeout(settle, 80)
    else finish()
  }
  function toggle() {
    if (done) return moveAway(task)
    if (checking) {
      clearTimeout(timer)
      target = undefined
      checking = false
      return
    }
    checking = true
    target = { ...task }
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) finish()
    else timer = setTimeout(settle, 420)
  }
  // Afterwards, as state has its old value again while this goes away.
  onDestroy(() => {
    if (target) queueMicrotask(finish)
  })

  const opens = $derived(`${can.change && !done ? 'Change' : 'Show'} ${nameOf(task)}`)
  // The whole row opens it. Only the circle checks it off, so that never happens
  // by accident.
  function onclick(event: MouseEvent) {
    if ((event.target as Element).closest('a, button')) return
    onopen(task)
  }
</script>

<svelte:window onpagehide={finish} />

<li>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class={['task', { done, checking, fresh: isFresh(task.id) }]} data-task={task.id} {onclick}>
    {#if can.complete}
      <button type="button" bind:this={circle} class={['check', { important: task.priority < 4 }]} style:--color={priorityColor(task.priority)} aria-label="{done ? 'Uncheck' : 'Check off'} {nameOf(task)}" onclick={toggle}><Icon name="check" size={15} /></button>
    {:else}
      <span class="bullet" style:background={priorityColor(task.priority)}>{#if done}<Icon name="check" size={13} />{/if}</span>
    {/if}
    <div class="grow">
      {#if hasLink(task.content)}
        <!-- A button can't have links in it, so this one is behind the text. -->
        <div class="linked"><button type="button" class="cover" aria-label={opens} onclick={() => onopen(task)}></button><span class="content"><Inline text={task.content} name /></span></div>
      {:else}<button type="button" class="name" aria-label={opens} onclick={() => onopen(task)}><span class="content"><Inline text={task.content} name /></span></button>{/if}
      {#if task.description && !done}<p class="description muted small prose"><Linkify text={task.description} /></p>{/if}
      {#if !done && (task.due_date || task.labels.length || task.guest_name)}
        <p class="meta muted">
          {#if task.due_date}<span class={urgency} title={task.recurrence ? describeRule(task.recurrence) : undefined}><Icon name="calendar" size={13} />{formatSchedule(task, today)}{#if task.recurrence}<Icon name="repeat" size={13} />{/if}</span>{/if}
          {#each task.labels as label (label)}<span class="label">@{label}</span>{/each}
          {#if task.guest_name}<span><Icon name="user" size={13} />{task.guest_name}</span>{/if}
        </p>
      {/if}
    </div>
    {#if done && ondelete}<button type="button" class="icon-btn delete" title="Delete" aria-label="Delete {nameOf(task)}" onclick={() => ondelete(task)}><Icon name="trash" size={16} /></button>{/if}
  </div>
  {#if children.length && !done}
    <ul>{#each children as child (child.id)}<Self task={child} {tasks} {can} {today} {ontoggle} {onopen} />{/each}</ul>
  {/if}
</li>

<style>
  ul { padding-left: 34px; }
  .task { display: flex; align-items: flex-start; gap: 12px; margin: 0 -8px; padding: 12px 8px; border-bottom: 1px solid var(--line-soft); cursor: pointer; }
  @media (hover: hover) { .task:hover { background: var(--bg-row); } }
  .check { position: relative; display: grid; place-items: center; flex: none; width: 24px; height: 24px; border: 1.5px solid var(--color); border-radius: 50%; color: transparent; }
  .check::after { content: ''; position: absolute; inset: -11px; }
  .check.important { border-width: 2px; background: color-mix(in srgb, var(--color) 14%, transparent); }
  @media (hover: hover) { .check:hover { color: var(--color); } }
  .checking .check { background: var(--color); border-color: var(--color); color: var(--bg); animation: pop 0.25s ease-out; }
  .checking .content { color: var(--muted); text-decoration: line-through; }
  .checking { opacity: 0.55; transition: opacity 0.2s 0.2s; }
  .done .check { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .bullet { display: grid; place-items: center; flex: none; width: 8px; height: 8px; margin: 8px 4px 0; border-radius: 50%; }
  .done .bullet { width: 18px; height: 18px; margin: 3px 0 0; color: var(--bg); }
  .content { font-size: 16px; line-height: 1.5; overflow-wrap: anywhere; }
  .done .content { color: var(--muted); text-decoration: line-through; }
  .delete { margin: -4px -4px -4px 0; color: var(--muted); }
  .name { display: block; width: 100%; }
  .linked { position: relative; }
  .cover { position: absolute; inset: 0; }
  .linked .content { position: relative; }
  /* The rest shows when opening it. */
  .description { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; white-space: pre-wrap; overflow-wrap: anywhere; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 12px; font-size: 13px; }
  .meta span { display: inline-flex; align-items: center; gap: 4px; min-width: 0; overflow-wrap: anywhere; }
  .meta .overdue { color: var(--danger); }
  .meta .today { color: var(--today); font-weight: 600; }
  .meta .label { color: var(--accent); }
</style>
