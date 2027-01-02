<script lang="ts" module>
  import { setAriaStrings } from 'svelte-dnd-action'

  // Instead of its own keys. Those are the same for everything that has an order.
  setAriaStrings({ zoneActiveInstruction: 'Press Alt with the up or down arrow to move an item, if this list has an order of its own.', zoneDragDisabledInstruction: 'Use the menu of an item to move it.' })
</script>

<script lang="ts">
  // A list of tasks that can be reordered, also between lists of the same type.
  import { tick, untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
  import { keepTint, realClicks, startDragging, stopDragging } from '../lib/dragging'
  import { targetsOf, unshown } from '../lib/selection.svelte'
  import { setDragging } from '../lib/sync.svelte'
  import type { Task } from '../lib/types'
  import TaskItem from './TaskItem.svelte'

  interface Props {
    tasks: Task[]
    /** Enables dragging. Called with the new order after a drop in this list. */
    ondrop?: (ids: string[], moved: string) => void
    /** The user decides on the order, which can be changed with the keyboard too. */
    ordered?: boolean
    showProject?: boolean
    hideDate?: boolean
    card?: boolean
    /** Include subtasks that wait. */
    showWaiting?: boolean
  }
  let { tasks, ondrop, ordered = false, showProject, hideDate, card = false, showWaiting = false }: Props = $props()

  // Long lists are shown bit by bit, while scrolling.
  const PORTION = untrack(() => (card ? 25 : 100))
  let limit = $state(PORTION)
  let before: Task[] = []
  const shown = $derived.by(() => {
    const next = tasks.length > limit ? tasks.slice(0, limit) : tasks
    // Something else on the page changed. The library would go through all of them.
    if (next.length === before.length && next.every((task, i) => task === before[i])) return before
    return (before = next)
  })
  const showMore = (element: HTMLElement) => {
    // Takes up about as much space as what is left out, or everything below it
    // would move away when getting there.
    const list = element.previousElementSibling as HTMLElement
    element.style.height = `${Math.round((list.offsetHeight / limit) * (tasks.length - limit))}px`
    // The margin only counts for the element that scrolls.
    const observer = new IntersectionObserver(([entry]) => entry.isIntersecting && (limit += PORTION), { root: element.closest('[data-scrolls], main, dialog'), rootMargin: card ? '400px' : '1200px' })
    observer.observe(element)
    unshown.set(element, () => (limit = Infinity))
    return () => {
      observer.disconnect()
      unshown.delete(element)
    }
  }

  /** Mention how many there are when the entire selection comes along. */
  function transformDraggedElement(element: HTMLElement | undefined, task: unknown) {
    keepTint(element)
    const { length } = targetsOf(task as Task)
    if (element && length > 1) element.dataset.count = String(length)
  }

  // While dragging, the library decides what is in the list.
  let items = $state.raw<Task[]>(untrack(() => shown))
  let active = false
  $effect.pre(() => {
    const next = shown
    if (!active) items = next
  })

  function onconsider({ detail }: CustomEvent<DndEvent<Task>>) {
    active = true
    items = detail.items
    if (detail.info.trigger === TRIGGERS.DRAG_STARTED) {
      setDragging(true)
      startDragging()
    }
  }

  function onfinalize({ detail }: CustomEvent<DndEvent<Task>>) {
    active = false
    items = detail.items
    setDragging(false)
    if (stopDragging(detail.items.find(({ id }) => id === detail.info.id))) {
      // It went somewhere else.
    } else if (detail.info.trigger === TRIGGERS.DROPPED_INTO_ZONE) {
      const ids = detail.items.map(({ id }) => id)
      ondrop?.([...ids, ...tasks.slice(limit).map(({ id }) => id)], detail.info.id)
    }
    // Not every drop changes something.
    tick().then(() => { if (!active) items = shown })
  }
</script>

{#if ondrop}
  <div class={['list', { card }]} data-ordered={ordered || undefined} {@attach realClicks}
    {@attach fromAction(dndzone, () => ({ items, type: 'task', flipDurationMs: 0, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {}, delayTouchStart: 250, useCursorForDetection: true, transformDraggedElement }))}
    {onconsider} {onfinalize}>
    {#each items as task (task.id)}
      <div class="item"><TaskItem {task} {showProject} {hideDate} {card} {showWaiting} siblings={ordered ? tasks : undefined} /></div>
    {/each}
  </div>
{:else}
  <!-- Lists that can be dragged in get these roles from the library. -->
  <div class={['list', { card }]} role={shown.length ? 'list' : undefined}>
    {#each shown as task (task.id)}<div role="listitem"><TaskItem {task} {showProject} {hideDate} {card} {showWaiting} /></div>{/each}
  </div>
{/if}
{#if tasks.length > limit}
  <!-- Starts over for every portion, as it may stay within reach. -->
  {#key limit}<div {@attach showMore}></div>{/key}
{/if}

<style>
  /* Some height, so that empty lists can be dropped on. */
  .list { min-height: 12px; }
  .list.card { display: grid; gap: 8px; align-content: start; }
  .item { border-radius: 9px; }
  :global(#dnd-action-dragged-el) { background: var(--bg-raised); }
  :global(#dnd-action-dragged-el[data-count])::before {
    content: attr(data-count); position: absolute; top: -9px; right: -7px; z-index: 1; min-width: 22px; padding: 1px 6px; border-radius: 11px;
    background: var(--accent); color: var(--on-accent); font-size: 12.5px; font-weight: 700; text-align: center;
  }
  :global(#dnd-action-dragged-el:has(> .collapse)) { box-shadow: var(--shadow); }
  :global(#dnd-action-dragged-el .actions) { visibility: hidden; }
  /* Out of the way of what it is about to be dropped on. Only what is in it moves: the
     library lets go of an element that leaves the screen. */
  :global([data-over] #dnd-action-dragged-el) { background: none !important; box-shadow: none !important; opacity: 0.75 !important; }
  :global([data-over] #dnd-action-dragged-el > *) { translate: 14px 52px; background: var(--bg-raised); border-radius: 10px; box-shadow: var(--shadow); }
  /* While dragging, the button below a list belongs to it too. */
  :global([data-dragging]) .list { padding-bottom: 40px; margin-bottom: -40px; }
  :global([data-dragging]) .list.card { min-height: 80px; }
  /* Holding a task is for dragging it. */
  @media (hover: none) { .item { -webkit-touch-callout: none; user-select: none; -webkit-user-select: none; } }
  .item:focus { outline: none; }
</style>
