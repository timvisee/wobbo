<script lang="ts">
  // Completed tasks, to bring back, open or delete.
  import { deleteTasks, reopenTask } from '../lib/actions'
  import { resumeKeys } from '../lib/keys'
  import { openTask } from '../lib/router.svelte'
  import { project } from '../lib/store.svelte'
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
</script>

<ul class={{ card }}>
  {#each shown as task (task.id)}
    <li class="row">
      <button type="button" class="reopen" title="Reopen" aria-label="Reopen {task.content}" onclick={() => { reopenTask($state.snapshot(task), $state.snapshot(tasks)); void resumeKeys() }}><Icon name="check" size={12} /></button>
      <button type="button" class="open grow muted" onclick={() => openTask(task.id)}>{task.content}</button>
      {#if showProject}<span class="muted small">{project(task.project_id)?.name}</span>{/if}
      <button type="button" class="icon-btn delete" title="Delete" aria-label="Delete {task.content}" onclick={() => { deleteTasks([$state.snapshot(task)]); void resumeKeys() }}><Icon name="trash" size={16} /></button>
    </li>
  {/each}
</ul>
{#if tasks.length > shown.length}<button type="button" class="link small more" onclick={() => (more += 50)}>{tasks.length - shown.length} more completed</button>{/if}

<style>
  .delete { margin: -5px 0; color: var(--muted); }
  @media (hover: hover) { .delete { opacity: 0; } li:hover .delete, .delete:focus-visible { opacity: 1; } }
  /* As wide as other tasks, with the circles and text below each other. */
  ul { --side: 8px; margin: 0 -6px; }
  ul.card { --side: 11px; margin: 0; }
  li { gap: 10px; position: relative; padding: 7px var(--side); }
  li:not(:last-child)::after { content: ''; position: absolute; inset: auto var(--side) 0; border-bottom: 1px solid var(--line-soft); }
  .reopen { position: relative; flex: none; display: grid; place-items: center; width: 17px; height: 17px; margin: 0 1px; border-radius: 50%; background: var(--p4); color: var(--bg); }
  .reopen::after { content: ''; position: absolute; inset: -10px; }
  .reopen:hover { background: var(--accent); }
  .open:hover { color: var(--text); }
  .grow { overflow-wrap: anywhere; }
  .more { padding: 8px 2px; }
</style>
