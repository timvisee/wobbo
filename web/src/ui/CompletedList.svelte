<script lang="ts">
  import { formatDate, localDate } from '../lib/dates'
  import { reopenTask } from '../lib/actions'
  import { openTask } from '../lib/router.svelte'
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
        .filter((task) => task.completed_at && found(task))
        .sort((a, b) => b.completed_at! - a.completed_at!),
  )
  const groups = $derived(Object.entries(Object.groupBy(tasks ?? [], (task) => localDate(task.completed_at!))))

  const PORTION = 200
  let limit = $state(PORTION)
  let search = $state('')
  let missing = $state(false)
  const found = (task: Task) => task.content.toLowerCase().includes(search.trim().toLowerCase())

  $effect(() => {
    // Load again whenever anything changes, or a bit after typing.
    void store.tasks
    const query = new URLSearchParams({ limit: `${limit}`, ...(projectId && { project_id: projectId }), ...(search.trim() && { search: search.trim() }) })
    const timer = setTimeout(() => {
      load<Task[]>(`/tasks/completed?${query}`)
        .then((result) => {
          if (result) loaded = result
          missing = !result
        })
        .catch((error) => {
          missing = !loaded
          showError(error)
        })
    }, search ? 250 : 0)
    return () => clearTimeout(timer)
  })
</script>

<input class="field" type="search" placeholder="Find a completed task" aria-label="Find a completed task" bind:value={search} />
{#each groups as [day, list] (day)}
  <h2>{formatDate(day, store.today)}</h2>
  <ul>
    {#each list ?? [] as task (task.id)}
      <li class="row">
        <button type="button" class="reopen" title="Reopen" aria-label="Reopen {task.content}" onclick={() => reopenTask($state.snapshot(task))}><Icon name="check" size={13} /></button>
        <button type="button" class="open grow muted" onclick={() => openTask(task.id)}>{task.content}</button>
        {#if !projectId}<span class="muted small">{project(task.project_id)?.name}</span>{/if}
      </li>
    {/each}
  </ul>
{:else}
  {#if missing}<Empty icon="offline" title="Not available right now" text="Completed tasks can be seen offline once you have opened this page before." />
  {:else if tasks && search.trim()}<Empty icon="search" title="Nothing found" />
  {:else if tasks}<Empty icon="done" title="Nothing completed yet" text="Tasks you complete show up here, and can be brought back." />{/if}
{/each}
{#if loaded && loaded.length >= limit}<button type="button" class="btn more" onclick={() => (limit += PORTION)}>Show more</button>{/if}

<style>
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  li { padding: 8px 2px; border-bottom: 1px solid var(--line); }
  li .reopen { position: relative; flex: none; display: grid; place-items: center; width: 19px; height: 19px; border-radius: 50%; background: var(--p4); color: var(--bg); }
  li .reopen::after { content: ''; position: absolute; inset: -10px; }
  .open:hover { color: var(--text); }
  .more { margin-top: 14px; }
  li .reopen:hover { background: var(--accent); }
  .grow { overflow-wrap: anywhere; }
</style>
