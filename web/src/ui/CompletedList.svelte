<script lang="ts">
  import { formatDate, localDate } from '../lib/dates'
  import { deleteTasks } from '../lib/actions'
  import { CompletedTasks } from '../lib/completed.svelte'
  import { store } from '../lib/store.svelte'
  import CompletedRows from './CompletedRows.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  let { projectId }: { projectId?: string } = $props()

  let search = $state('')
  const completed = new CompletedTasks(() => ({ projectId, search }))
  const tasks = $derived(completed.tasks)
  const groups = $derived(Object.entries(Object.groupBy(tasks ?? [], (task) => localDate(task.completed_at!))))

  function removeAll() {
    const all = $state.snapshot(tasks!)
    const what = all.length === 1 ? 'this completed task' : `these ${all.length} completed tasks`
    if (confirm(`Delete ${what}? You can restore them from the trash for a while. Your statistics stay the same.`)) deleteTasks(all)
  }
</script>

<div class="top">
  <input class="field" type="search" placeholder="Find a completed task" aria-label="Find a completed task" bind:value={search} />
  {#if tasks?.length}<button type="button" class="btn" onclick={removeAll}><Icon name="trash" size={16} />{search.trim() ? 'Delete these' : 'Delete all'}</button>{/if}
</div>
{#each groups as [day, list] (day)}
  <h2>{formatDate(day, store.today)}</h2>
  <CompletedRows tasks={list ?? []} showProject={!projectId} />
{:else}
  {#if completed.missing}<Empty icon="offline" title="Not available right now" text="Completed tasks can be seen offline once you have opened this page before." />
  {:else if tasks && search.trim()}<Empty icon="search" title="Nothing found" />
  {:else if tasks}<Empty icon="done" title="Nothing completed yet" text="Tasks you complete show up here, and can be brought back." />
  {:else}<Loading />{/if}
{/each}
{#if completed.hasMore}<button type="button" class="btn more" onclick={completed.more}>Show more</button>{/if}

<style>
  .top { display: flex; gap: 8px; }
  .top .field { flex: 1; min-width: 0; }
  .top .btn { display: flex; align-items: center; gap: 7px; flex: none; }
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  .more { margin-top: 14px; }
</style>
