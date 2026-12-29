<script lang="ts">
  // A list of tasks that can be reordered, also between lists of the same type.
  import { tick, untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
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
  const PORTION = 100
  let limit = $state(PORTION)
  const shown = $derived(tasks.length > limit ? tasks.slice(0, limit) : tasks)
  const showMore = (element: HTMLElement) => {
    // Takes up about as much space as what is left out, or everything below it
    // would move away when getting there.
    const list = element.previousElementSibling as HTMLElement
    element.style.height = `${Math.round((list.offsetHeight / limit) * (tasks.length - limit))}px`
    // The margin only counts for the element that scrolls.
    const observer = new IntersectionObserver(([entry]) => entry.isIntersecting && (limit += PORTION), { root: element.closest('main, dialog'), rootMargin: '1200px' })
    observer.observe(element)
    return () => observer.disconnect()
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
    if (detail.info.trigger === TRIGGERS.DRAG_STARTED) setDragging(true)
  }

  function onfinalize({ detail }: CustomEvent<DndEvent<Task>>) {
    active = false
    items = detail.items
    setDragging(false)
    if (detail.info.trigger === TRIGGERS.DROPPED_INTO_ZONE) {
      const ids = detail.items.map(({ id }) => id)
      ondrop?.([...ids, ...tasks.slice(limit).map(({ id }) => id)], detail.info.id)
    }
    // Not every drop changes something.
    tick().then(() => { if (!active) items = shown })
  }
</script>

{#if ondrop}
  <div class={['list', { card }]} data-ordered={ordered || undefined}
    {@attach fromAction(dndzone, () => ({ items, type: 'task', flipDurationMs: 0, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {}, delayTouchStart: 250 }))}
    {onconsider} {onfinalize}>
    {#each items as task (task.id)}
      <div class="item"><TaskItem {task} {showProject} {hideDate} {card} {showWaiting} /></div>
    {/each}
  </div>
{:else}
  <div class={['list', { card }]}>
    {#each shown as task (task.id)}<div><TaskItem {task} {showProject} {hideDate} {card} {showWaiting} /></div>{/each}
  </div>
{/if}
{#if tasks.length > limit}
  <!-- Starts over for every portion, as it may stay within reach. -->
  {#key limit}<div {@attach showMore}></div>{/key}
{/if}

<style>
  /* Some height, so that empty lists can be dropped on. */
  .list { min-height: 12px; }
  .list.card { display: grid; gap: 8px; align-content: start; min-height: 40px; }
  .item { border-radius: 9px; }
  :global(#dnd-action-dragged-el) { background: var(--bg-raised); }
  .item:focus { outline: none; }
</style>
