<script lang="ts">
  import { api } from '../lib/api'
  import { formatDate, localDate } from '../lib/dates'
  import { project, reopenTask, showError, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import Icon from './Icon.svelte'

  let { projectId }: { projectId?: string } = $props()

  let tasks = $state<Task[]>()
  const groups = $derived(Object.entries(Object.groupBy(tasks ?? [], (task) => localDate(task.completed_at!))))

  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    api<Task[]>('GET', `/tasks/completed${projectId ? `?project_id=${projectId}` : ''}`)
      .then((result) => (tasks = result))
      .catch(showError)
  })
</script>

{#each groups as [day, list] (day)}
  <h2>{formatDate(day, store.today)}</h2>
  <ul>
    {#each list ?? [] as task (task.id)}
      <li class="row">
        <button type="button" title="Reopen" aria-label="Reopen {task.content}" onclick={() => reopenTask(task.id)}><Icon name="check" size={13} /></button>
        <span class="grow muted">{task.content}</span>
        {#if !projectId}<span class="muted small">{project(task.project_id)?.name}</span>{/if}
      </li>
    {/each}
  </ul>
{:else}
  {#if tasks}<p class="muted">Completed tasks show up here.</p>{/if}
{/each}

<style>
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  li { padding: 8px 2px; border-bottom: 1px solid var(--line); }
  li button { display: grid; place-items: center; width: 19px; height: 19px; border-radius: 50%; background: var(--p4); color: var(--bg); }
  li button:hover { background: var(--accent); }
  .grow { overflow-wrap: anywhere; }
</style>
