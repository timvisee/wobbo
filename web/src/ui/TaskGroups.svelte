<script lang="ts">
  // Tasks from several projects, in the groups that the user chose.
  import { groupsOf } from '../lib/view.svelte'
  import type { View } from '../lib/views'
  import type { Task } from '../lib/types'
  import TaskList from './TaskList.svelte'

  let { tasks, view }: { tasks: Task[]; view: View } = $props()
</script>

{#each groupsOf(tasks, view) as { key, title, tasks: inside } (key)}
  <section>
    {#if title}<h2 class={{ overdue: key === 'overdue' }}>{title} <span class="muted small">{inside.length}</span></h2>{/if}
    <TaskList tasks={inside} showProject={view.group !== 'project'} hideDate={key === 'today'} showWaiting={view.waiting} />
  </section>
{/each}

<style>
  section { margin-bottom: 22px; }
  h2 { padding: 6px 2px; border-bottom: 1px solid var(--line); }
  h2 .small { font-weight: 400; margin-left: 3px; }
  .overdue { color: var(--danger); }
</style>
