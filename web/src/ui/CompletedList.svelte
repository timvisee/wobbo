<script lang="ts">
  import { formatDate, localDate } from '../lib/dates'
  import { reopenTask } from '../lib/actions'
  import { project, store } from '../lib/store.svelte'
  import { load } from '../lib/sync.svelte'
  import { showError } from '../lib/toasts.svelte'
  import type { Task } from '../lib/types'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'

  let { projectId }: { projectId?: string } = $props()

  let loaded = $state<Task[]>()
  // What was completed on this device may not have reached the server yet.
  const local = $derived(new Map(store.tasks.map((task) => [task.id, task])))
  const tasks = $derived(
    loaded &&
      [
        ...store.tasks.filter((task) => !projectId || task.project_id === projectId),
        ...loaded.filter(({ id }) => !local.has(id)),
      ]
        .filter((task) => task.completed_at)
        .sort((a, b) => b.completed_at! - a.completed_at!),
  )
  const groups = $derived(Object.entries(Object.groupBy(tasks ?? [], (task) => localDate(task.completed_at!))))

  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    load<Task[]>(`/tasks/completed${projectId ? `?project_id=${projectId}` : ''}`)
      .then((result) => (loaded = result ?? []))
      .catch(showError)
  })
</script>

{#each groups as [day, list] (day)}
  <h2>{formatDate(day, store.today)}</h2>
  <ul>
    {#each list ?? [] as task (task.id)}
      <li class="row">
        <button type="button" title="Reopen" aria-label="Reopen {task.content}" onclick={() => reopenTask($state.snapshot(task))}><Icon name="check" size={13} /></button>
        <span class="grow muted">{task.content}</span>
        {#if !projectId}<span class="muted small">{project(task.project_id)?.name}</span>{/if}
      </li>
    {/each}
  </ul>
{:else}
  {#if tasks}<Empty icon="done" title="Nothing completed yet" text="Tasks you complete show up here, and can be brought back." />{/if}
{/each}

<style>
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  li { padding: 8px 2px; border-bottom: 1px solid var(--line); }
  li button { display: grid; place-items: center; width: 19px; height: 19px; border-radius: 50%; background: var(--p4); color: var(--bg); }
  li button:hover { background: var(--accent); }
  .grow { overflow-wrap: anywhere; }
</style>
