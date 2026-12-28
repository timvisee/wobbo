<script lang="ts">
  // A list of tasks that can be reordered, also between lists of the same type.
  import { untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
  import { setDragging } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import TaskItem from './TaskItem.svelte'

  interface Props {
    tasks: Task[]
    /** Enables dragging. Called with the new order after a drop in this list. */
    ondrop?: (ids: string[], moved: string) => void
    showProject?: boolean
    hideDate?: boolean
    card?: boolean
  }
  let { tasks, ondrop, showProject, hideDate, card = false }: Props = $props()

  // While dragging, the library decides what is in the list.
  let items = $state.raw<Task[]>(untrack(() => tasks))
  let active = false
  $effect.pre(() => {
    const next = tasks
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
    if (detail.info.trigger === TRIGGERS.DROPPED_INTO_ZONE) ondrop?.(detail.items.map(({ id }) => id), detail.info.id)
  }
</script>

{#if ondrop}
  <div class={['list', { card }]}
    {@attach fromAction(dndzone, () => ({ items, type: 'task', flipDurationMs: 0, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {}, delayTouchStart: 250 }))}
    {onconsider} {onfinalize}>
    {#each items as task (task.id)}
      <div class="item"><TaskItem {task} {showProject} {hideDate} {card} /></div>
    {/each}
  </div>
{:else}
  <div class={['list', { card }]}>
    {#each tasks as task (task.id)}<div><TaskItem {task} {showProject} {hideDate} {card} /></div>{/each}
  </div>
{/if}

<style>
  /* Some height, so that empty lists can be dropped on. */
  .list { min-height: 12px; }
  .list.card { display: grid; gap: 8px; align-content: start; min-height: 40px; }
  .item { background: var(--bg); border-radius: 9px; }
  .item:focus { outline: none; }
</style>
