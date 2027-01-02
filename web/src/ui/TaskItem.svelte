<script lang="ts">
  import { nameOf } from '../lib/prose'
  import { isPressed } from '../lib/pressed'
  import { resumeKeys } from '../lib/keys'
  import { foldedTasks } from '../lib/folding.svelte'
  import { isFresh } from '../lib/fresh.svelte'
  import { onDestroy, tick, untrack } from 'svelte'
  import { completeTask, reopenTask, reorderTasks, updateTasks } from '../lib/actions'
  import { describeRipeness, isFlexible, nextTurn, ripeness } from '../lib/chores'
  import { addDays, describeRule, formatSchedule, formatTime } from '../lib/dates'
  import { hasLink, summaryOf } from '../lib/prose'
  import { openTask } from '../lib/router.svelte'
  import { settings } from '../lib/settings.svelte'
  import { clearSelection, isSelected, selectRange, selectedTasks, toggleSelected } from '../lib/selection.svelte'
  import { blockerName, isWaiting, membersOf, person, project, schedule, store, subtasksOf, task as findTask, waitingFor } from '../lib/store.svelte'
  import { PRIORITY_NAMES, labelColor, priorityColor } from '../lib/theme.svelte'
  import { onSignedOut } from '../lib/sync.svelte'
  import { suggestSwiping, swipes, type Swipe } from '../lib/touch'
  import type { Schedule, Task } from '../lib/types'
  import { offerUnfinished } from '../lib/unfinished'
  import { formatWait } from '../lib/waiting'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Inline from './Inline.svelte'
  import Icon from './Icon.svelte'
  import Links from './Links.svelte'
  import Popover from './Popover.svelte'
  import ProjectMark from './ProjectMark.svelte'
  import Ripeness from './Ripeness.svelte'
  import Self from './TaskItem.svelte'
  import TaskEditor, { type Defaults } from './TaskEditor.svelte'
  import TaskMenu from './TaskMenu.svelte'
  import { pending } from '../lib/toasts.svelte'

  interface Props {
    task: Task
    /** Mention the project, in lists that mix projects. */
    showProject?: boolean
    /** Leave out the date, in lists for a single day. */
    hideDate?: boolean
    card?: boolean
    showWaiting?: boolean
    /** The list that it's in, when the user decides on the order. */
    siblings?: Task[]
  }
  let { task, showProject = false, hideDate = false, card = false, showWaiting = false, siblings }: Props = $props()

  const textId = $props.id()
  const done = $derived(task.completed_at !== null)
  /** The first line of the description. */
  const summary = $derived(summaryOf(task.description))
  /** The circle only shows this as a color. Svelte doesn't know this attribute yet. */
  const priorityNote = $derived(task.priority < 4 ? { 'aria-description': `Priority: ${PRIORITY_NAMES[task.priority]}` } : {})
  const children = $derived(subtasksOf(task.id))
  const waiting = $derived(!done && isWaiting(task))
  const held = $derived(done ? 0 : waitingFor(task.id).length)
  const until = $derived(waiting ? formatWait(task, store.today, blockerName) : '')
  const open = $derived(children.filter((child) => child.completed_at === null))
  const remaining = $derived(showWaiting || waiting ? open : open.filter((child) => !isWaiting(child)))
  const assignee = $derived(task.assignee_id ? person(task.project_id, task.assignee_id) : undefined)
  const where = $derived(showProject ? project(task.project_id) : undefined)
  // Lists that mix projects are about what to do next, so keep those short.
  const unfold = $derived(!(foldedTasks.get(task.id) ?? (settings().subtasks === 'folded' || (settings().subtasks === 'projects' && showProject))))
  const progress = $derived(`${children.length - open.length}/${children.length}`)
  const due = $derived.by(() => {
    if (!task.due_date) return ''
    if (hideDate) return task.due_time ? formatTime(task.due_time) : ''
    return formatSchedule(task, store.today)
  })
  const ripe = $derived(done ? null : ripeness(task, store.today))
  const next = $derived(task.turns?.length ? nextTurn(task, membersOf(task.project_id)) : undefined)
  const urgency = $derived.by(() => {
    if (!task.due_date || done || isFlexible(task)) return ''
    if (task.due_date < store.today) return 'overdue'
    if (task.due_date === store.today) return 'today'
    return task.due_date === addDays(store.today, 1) ? 'tomorrow' : ''
  })

  // Completing shows a short animation first. It's cut short when the task or
  // the page goes away, so that the task is always completed.
  let completing = $state(false)
  /** Swiped off the screen, on the way to being completed. */
  let away = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  let target: Task | undefined
  function stop() {
    clearTimeout(timer)
    pending.delete(stop)
    target = undefined
    completing = false
    away = false
  }
  function finish() {
    const completed = target
    stop()
    if (!completed) return
    completeTask(completed)
    void resumeKeys()
  }
  /** Moves the others, so not while one of those is being clicked. */
  function settle() {
    if (isPressed()) timer = setTimeout(settle, 80)
    else finish()
  }
  function toggle() {
    if (done) reopenTask(task)
    else if (completing) stop()
    else {
      completing = true
      target = { ...task }
      pending.add(stop)
      if (matchMedia('(prefers-reduced-motion: reduce)').matches) finish()
      else timer = setTimeout(settle, 380)
    }
  }
  // Not once it's too late to save anything.
  const saveAll = () => {
    finish()
    applyPicked()
  }
  onSignedOut.add(saveAll)
  onDestroy(() => {
    onSignedOut.delete(saveAll)
    if (target) queueMicrotask(finish)
  })
  function tapped() {
    if (!done && !completing && !card) suggestSwiping()
    toggle()
  }

  // To the right completes it, to the left opens the calendar.
  let swipe = $state.raw<Swipe | null>(null)
  let scheduling = $state(false)
  /** What is being picked. Applied afterwards, as the task can move to another place in the list. */
  let picking = $state.raw<Schedule>()
  // The same, but state has its old value again while this goes away. That would apply it twice.
  let toApply: Schedule | undefined
  function pick(next: Schedule) {
    picking = toApply = next
  }
  function applyPicked() {
    const next = toApply
    picking = toApply = undefined
    if (next && JSON.stringify(next) !== JSON.stringify(schedule(task))) updateTasks([task], () => next, 'rescheduled')
    return !!next
  }
  $effect(() => {
    if (!scheduling) untrack(() => { if (applyPicked()) void resumeKeys() })
  })
  onDestroy(() => {
    const [next, from] = [toApply, $state.snapshot(task)]
    // Afterwards, as lists such as that of messages can't change while the page does.
    if (next) queueMicrotask(() => updateTasks([findTask(from.id) ?? from], () => next, 'rescheduled'))
  })
  let scheduleAt = $state<{ x: number; y: number }>()
  let row: HTMLElement
  const canSwipe = () => !done && !card && !completing && !selectedTasks().length
  function swiped(right: boolean) {
    if (right) {
      toggle()
      away = completing
      return
    }
    const { right: x, bottom: y } = row.getBoundingClientRect()
    scheduleAt = { x, y }
    // Or letting go would close it again.
    setTimeout(() => (scheduling = true))
  }

  // On a touch screen, tapping selects more tasks once there is a selection.
  const tapSelects = () => matchMedia('(hover: none)').matches && selectedTasks().length > 0
  // Holding Ctrl or Shift selects tasks. Not in the details of a task, where
  // the subtasks are not part of the page.
  const selected = $derived(isSelected(task.id))
  const selects = (event: MouseEvent) => {
    const target = event.target as Element
    return !done && event.button === 0 && (event.ctrlKey || event.metaKey || event.shiftKey || (tapSelects() && !target.closest('.fold'))) && !target.closest('a, [popover]') && !!target.closest('main')
  }
  function onmousedowncapture(event: MouseEvent) {
    if (!selects(event)) return
    // Neither select text nor start dragging.
    event.preventDefault()
    event.stopPropagation()
  }
  function onclickcapture(event: MouseEvent) {
    if (!selects(event)) return
    event.preventDefault()
    event.stopPropagation()
    const from = document.activeElement?.closest<HTMLElement>('[data-task]') ?? undefined
    if (event.shiftKey) selectRange(row, { from, add: event.ctrlKey || event.metaKey })
    else toggleSelected(task.id, row)
    ;(event.currentTarget as Element).querySelector<HTMLElement>('[data-open]')?.focus({ preventScroll: true })
  }
  /** All of the row opens the task, apart from what does something else. */
  function onclick(event: MouseEvent) {
    if (!(event.target as Element).closest('button, a, [popover]')) view()
  }
  function view() {
    clearSelection()
    openTask(task.id)
  }

  // Adding others in front of it.
  let adding = $state(false)
  let unfinished = $state<Defaults>({})
  let gone = false
  onDestroy(() => (gone = true))
  function onunfinished(draft: Defaults) {
    unfinished = draft
    queueMicrotask(() => gone && offerUnfinished(draft))
  }
  function place(added: Task[]) {
    // What was typed can put it elsewhere.
    const ids = added.filter((each) => each.project_id === task.project_id && each.section_id === task.section_id && each.parent_id === task.parent_id).map(({ id }) => id)
    if (siblings && ids.length) reorderTasks(siblings.flatMap(({ id }) => (ids.includes(id) ? [] : id === task.id ? [...ids, id] : [id])))
  }
  async function stopAdding() {
    unfinished = {}
    adding = false
    await tick()
    row?.querySelector<HTMLElement>('[data-open]')?.focus({ preventScroll: true })
  }
  /** Not a part of the task to drag it by. Buttons and fields are left alone already. */
  const still = (element: HTMLElement) => {
    const stop = (event: Event) => { if (!(event.target as Element).closest('button, a, input, textarea, select')) event.stopPropagation() }
    for (const name of ['mousedown', 'touchstart']) element.addEventListener(name, stop, { passive: true })
  }

  let menuOpen = $state(false)
  let menuAt = $state<{ x: number; y: number }>()
  function oncontextmenu(event: MouseEvent) {
    // A long press on a touch screen is for dragging.
    if (done || !matchMedia('(hover: hover)').matches || (event.target as Element).closest('[popover], a[target]')) return
    event.preventDefault()
    if (!selected) clearSelection()
    menuAt = { x: event.clientX, y: event.clientY }
    const show = () => (menuOpen = true)
    // Some systems do this while the button is still down. Releasing it would
    // close the menu again in Firefox.
    if (event.buttons & 2) addEventListener('mouseup', () => setTimeout(show), { once: true })
    else show()
  }
</script>

<svelte:window onpagehide={finish} />

{#snippet text()}
      {#if selected}<span class="visually-hidden">Selected:</span>{/if}
      <span class="content"><Inline text={task.content} name /></span>
      {#if summary}<span class="description truncate"><Links text={summary} /></span>{/if}
      {#if due || (task.recurrence && hideDate) || (card && children.length) || task.comment_count || task.labels.length || where || until || held}
        <span class="meta">
          {#if until}<span class="until"><Icon name="wait" size={13} /><span>Waiting {until}</span></span>{/if}
          {#if ripe}
            <span title={describeRule(task.recurrence!)}><Ripeness {...ripe} />{#if ripe.phase === 'good'}<span class="visually-hidden">Good time,</span>{/if}{describeRipeness(task, store.today, true)}</span>
          {:else if due || task.recurrence}
            <span class={urgency} title={task.recurrence ? describeRule(task.recurrence) : undefined}>
              {#if !hideDate}<Icon name="calendar" size={13} />{/if}{#if urgency === 'overdue'}<span class="visually-hidden">Overdue,</span> {/if}{due}{#if task.recurrence}<Icon name="repeat" size={13} />{/if}
            </span>
          {/if}
          {#if card && children.length}<span><Icon name="subtasks" size={13} />{progress}</span>{/if}
          {#if held}<span title="{held === 1 ? 'A task waits' : `${held} tasks wait`} for this to be done"><Icon name="wait" size={13} />{held} waiting for this</span>{/if}
          {#if task.comment_count}<span><Icon name="comment" size={13} />{task.comment_count}<span class="visually-hidden"> {task.comment_count === 1 ? 'comment' : 'comments'}</span></span>{/if}
          {#each task.labels as label (label)}<span style:color={labelColor(label)}>@{label}</span>{/each}
          {#if where}<span class="narrow"><span class="mark"><ProjectMark project={where} small /></span>{where.name}</span>{/if}
        </span>
      {/if}
{/snippet}

{#if adding}
  <div class={['above', { inboard: card }]} {@attach still}>
    <TaskEditor defaults={{ project_id: task.project_id, section_id: task.section_id, parent_id: task.parent_id ?? undefined, ...unfinished }} onadded={place} onclose={stopAdding} {onunfinished} />
  </div>
{/if}
<div class={['collapse', { completing }]}>
  {#if swipe || away}
    <div class={['behind', { left: swipe && swipe.x < 0, armed: away || swipe?.armed }]} aria-hidden="true">
      {#if swipe && swipe.x < 0}Schedule<Icon name="calendar" size={20} />{:else}<Icon name="check" size={20} />Complete{/if}
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class={['task', { card, done, completing, selected, waiting, swiping: swipe, away, fresh: isFresh(task.id) }]} style:translate={swipe ? `${swipe.x}px` : undefined} data-task={task.id} bind:this={row} {@attach swipes(canSwipe, (next) => (swipe = next), swiped)} {oncontextmenu} {onmousedowncapture} {onclickcapture} {onclick}>
    <button type="button" class={['check', { important: task.priority < 4 }]} style:--color={priorityColor(task.priority)}
      aria-label={done ? `Reopen ${nameOf(task)}` : `Complete ${nameOf(task)}`} title={task.priority < 4 ? `Priority: ${PRIORITY_NAMES[task.priority]}` : undefined} onclick={tapped}>
      <Icon name="check" size={13} />
    </button>
    {#if hasLink(task.content) || hasLink(summary)}
      <!-- A button can't have links in it, so this one is behind the text. -->
      <div class="main linked">
        <button type="button" class="cover" data-open aria-labelledby={textId} {...priorityNote} onclick={view}></button>
        <span class="over" id={textId}>{@render text()}</span>
      </div>
    {:else}<button type="button" class="main" data-open {...priorityNote} onclick={view}>{@render text()}</button>{/if}
    {#if !done}
      <div class="actions">
        <Popover label="Date" bind:open={scheduling} bind:at={scheduleAt}>
          {#snippet button()}<Icon name="calendar" />{/snippet}
          {#snippet children(close)}<DatePicker value={picking ?? schedule(task)} onchange={(change) => pick(change(picking ?? schedule(task)))} {close} />{/snippet}
        </Popover>
        <Popover label="More actions" bind:open={menuOpen} bind:at={menuAt}>
          {#snippet button()}<Icon name="more" />{/snippet}
          {#snippet children(close)}<TaskMenu {task} {close} onabove={siblings && (() => (adding = true))} />{/snippet}
        </Popover>
      </div>
    {/if}
    {#if !card && children.length}
      <button type="button" class={['fold', { unfold }]} aria-expanded={unfold} aria-label="Subtasks, {progress} done" title="Show or hide subtasks"
        onclick={() => foldedTasks.set(task.id, unfold)}>
        <Icon name="subtasks" size={13} />{progress}<Icon name="down" size={13} />
      </button>
    {/if}
    {#if assignee}
      {#if next}<span class="turn" title="{assignee.name}’s turn, then {next.name}"><Avatar id={assignee.id} name={assignee.name} /><span class="badge"><Icon name="repeat" size={10} /></span></span>
      {:else}<Avatar id={assignee.id} name={assignee.name} />{/if}
    {/if}
    {#if where}
      <a class="where small muted" href={where.is_inbox ? '/inbox' : `/project/${where.id}`} draggable="false">
        <span class="truncate">{where.name}</span><span class="mark"><ProjectMark project={where} small /></span>
      </a>
    {/if}
  </div>
</div>
{#if !card && unfold && open.length}
  <div class="children">
    {#each remaining as child (child.id)}<Self task={child} {showWaiting} siblings={children} />{/each}
    {#if remaining.length < open.length}<p class="small muted">{open.length - remaining.length} waiting</p>{/if}
  </div>
{/if}

<style>
  .above { margin-block: 6px; cursor: auto; }
  /* Not `card`, which has a border of its own. */
  .above.inboard { margin-block: 0 8px; }
  .collapse { display: grid; grid-template-rows: 1fr; }
  .collapse.completing { grid-template-rows: 0fr; opacity: 0; transition: grid-template-rows 0.18s 0.2s ease-in, opacity 0.18s 0.18s; }
  .collapse.completing > .task { min-height: 0; overflow: hidden; padding-block: 0; transition: padding 0.18s 0.2s; }
  .task { display: flex; align-items: flex-start; gap: 10px; padding: 9px 8px; margin: 0 -6px; border-radius: 8px; position: relative; scroll-margin: 90px; cursor: pointer; }
  .collapse > * { grid-area: 1 / 1; min-width: 0; }
  .task:not(.card) { touch-action: pan-y pinch-zoom; }
  .task:not(.card, .swiping) { transition: translate 0.15s ease-out; }
  .task.swiping, .task.away { background: var(--bg); }
  :global(dialog) .task.swiping { background: var(--bg-dialog); }
  .task.away { translate: 110%; transition: translate 0.2s ease-out; }
  .behind { display: flex; align-items: center; gap: 8px; margin: 0 -6px; padding: 0 16px; border-radius: 8px; overflow: hidden; background: var(--bg-hover); color: var(--muted); font-size: 14px; font-weight: 600; }
  .behind.left { justify-content: flex-end; }
  .behind.armed { background: var(--accent); color: var(--on-accent); }
  .behind.armed :global(svg) { animation: pop 0.2s ease-out; }
  .task:not(.card)::after { content: ''; position: absolute; inset: auto 8px 0; border-bottom: 1px solid var(--line-soft); }
  .card { margin: 0; background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; padding: 9px 10px; box-shadow: 0 1px 2px rgb(20 40 32 / 0.05); }
  @media (hover: hover) {
    .task:hover { background: var(--bg-row); }
    .card:hover { background: var(--bg-raised); border-color: var(--p4); }
  }
  .task.selected, .task.selected:hover { background: color-mix(in srgb, var(--accent) 14%, var(--bg)); }
  .card.selected, .card.selected:hover { border-color: var(--accent); }
  .task:has([data-open]:focus-visible) { background: var(--bg-row); outline: 2px solid var(--accent); outline-offset: -2px; }
  [data-open]:focus-visible { outline: none; }
  .children { padding-left: 29px; }
  .check {
    display: grid; place-items: center; width: 19px; height: 19px; margin-top: 1px; flex: none;
    border: 1.5px solid var(--color); border-radius: 50%; color: transparent; position: relative; transition: background 0.12s, color 0.12s;
  }
  /* A larger target for fingers. */
  .check::after { content: ''; position: absolute; inset: -12px; }
  .check.important { border-width: 2px; background: color-mix(in srgb, var(--color) 14%, transparent); }
  @media (hover: hover) { .check:hover { color: var(--color); } }
  .done .check, .completing .check { background: var(--color); color: var(--bg); }
  .completing .check { animation: pop 0.25s ease-out; }
  .done .content, .completing .content { text-decoration: line-through; color: var(--muted); }
  .main, .over { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 1px; }
  .linked { position: relative; }
  .cover { position: absolute; inset: 0; }
  .over { position: relative; }
  .content { overflow-wrap: anywhere; }
  .description { color: var(--muted); font-size: 13px; }
  /* Not see-through, which would make the text hard to read. */
  .waiting .content { color: var(--muted); font-style: italic; }
  .waiting .check { border-style: dashed; }
  .until span { overflow-wrap: anywhere; }
  .children p { padding: 5px 8px; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 10px; font-size: 12.5px; color: var(--muted); }
  .meta > span { display: inline-flex; align-items: center; gap: 4px; min-width: 0; overflow-wrap: anywhere; }
  /* Next to the first line of what is long. */
  .meta > :is(.until, .narrow) { align-items: flex-start; }
  .until > :global(svg) { margin-top: 0.2em; }
  /* Below each other, whatever it is. */
  .mark { flex: none; display: grid; place-items: center; min-width: 8px; }
  .narrow .mark { height: 1.5em; }
  .where .mark { width: 16px; }
  .meta .overdue { color: var(--overdue); }
  .meta .today { color: var(--today); font-weight: 600; }
  .meta .tomorrow { color: var(--tomorrow); }
  .meta .narrow { display: none; }
  .where { display: flex; align-items: center; gap: 6px; max-width: 150px; margin-top: 2px; }
  .where:hover { color: var(--text); }
  .fold { display: flex; align-items: center; gap: 4px; height: 24px; margin-top: -1px; padding: 0 6px; border-radius: 6px; color: var(--muted); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  @media (hover: none) { .fold { position: relative; } .fold::after { content: ''; position: absolute; inset: -9px -8px; } }
  .fold:hover { background: var(--bg-hover); color: var(--text); }
  .fold :global(svg:last-child) { transition: transform 0.12s; transform: rotate(-90deg); }
  .fold.unfold :global(svg:last-child) { transform: none; }
  .turn { position: relative; display: grid; }
  .badge { position: absolute; right: -5px; bottom: -4px; display: grid; padding: 2px; border-radius: 50%; background: var(--bg-raised); color: var(--muted); }
  /* A finger on a laptop doesn't press what can't be seen. */
  .actions { display: flex; margin: -4px 0; opacity: 0; pointer-events: none; }
  .task:hover .actions, .actions:focus-within, .actions:has(:global([aria-expanded='true'])) { opacity: 1; pointer-events: auto; }
  /* On top of who it is for. */
  .card .actions { position: absolute; z-index: 1; top: 8px; right: 6px; background: var(--bg-raised); border-radius: 6px; }
  .card.selected .actions { background: color-mix(in srgb, var(--accent) 14%, var(--bg)); }
  /* Swiping opens the calendar, which can't be shown when this is hidden. */
  @media (hover: none) {
    .actions { display: none; }
    .task .actions:has(:global([aria-expanded='true'])) { display: flex; position: absolute; right: 8px; opacity: 0; }
  }
  @media (max-width: 760px) {
    .children { padding-left: 20px; }
    .where { display: none; }
    .meta .narrow { display: inline-flex; }
    .task:not(.card) { padding-block: 11px; }
  }
</style>
