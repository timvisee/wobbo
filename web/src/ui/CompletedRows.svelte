<script lang="ts">
  // Completed tasks, to bring back, open or delete.
  import { deleteTasks, reopenTask } from '../lib/actions'
  import { openTask } from '../lib/router.svelte'
  import { project } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import Icon from './Icon.svelte'

  let { tasks, showProject = false, most = Infinity }: { tasks: Task[]; showProject?: boolean; /** Show this many at first. */ most?: number } = $props()
  let more = $state(0)
  const shown = $derived(tasks.slice(0, most + more))
</script>

<ul>
  {#each shown as task (task.id)}
    <li class="row">
      <button type="button" class="reopen" title="Reopen" aria-label="Reopen {task.content}" onclick={() => reopenTask($state.snapshot(task))}><Icon name="check" size={13} /></button>
      <button type="button" class="open grow muted" onclick={() => openTask(task.id)}>{task.content}</button>
      {#if showProject}<span class="muted small">{project(task.project_id)?.name}</span>{/if}
      <button type="button" class="icon-btn delete" title="Delete" aria-label="Delete {task.content}" onclick={() => deleteTasks([$state.snapshot(task)])}><Icon name="trash" size={16} /></button>
    </li>
  {/each}
</ul>
{#if tasks.length > shown.length}<button type="button" class="link small more" onclick={() => (more += 50)}>{tasks.length - shown.length} more completed</button>{/if}

<style>
  .delete { margin: -5px 0; color: var(--muted); }
  @media (hover: hover) { .delete { opacity: 0; } li:hover .delete, .delete:focus-visible { opacity: 1; } }
  li { padding: 8px 2px; border-bottom: 1px solid var(--line); }
  .reopen { position: relative; flex: none; display: grid; place-items: center; width: 19px; height: 19px; border-radius: 50%; background: var(--p4); color: var(--bg); }
  .reopen::after { content: ''; position: absolute; inset: -10px; }
  .reopen:hover { background: var(--accent); }
  .open:hover { color: var(--text); }
  .grow { overflow-wrap: anywhere; }
  .more { padding: 8px 2px; }
</style>
