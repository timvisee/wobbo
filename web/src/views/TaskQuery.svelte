<script lang="ts">
  // Tasks across projects, for labels and assigned tasks.
  import { byDate } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import type { Defaults } from '../ui/TaskEditor.svelte'
  import TaskList from '../ui/TaskList.svelte'

  let { title, tasks, defaults, empty }: { title: string; tasks: Task[]; defaults?: Defaults; empty: string } = $props()
</script>

<div class="page">
  <header><h1>{title}</h1></header>
  <TaskList tasks={tasks.toSorted(byDate)} showProject />
  {#if defaults}<AddTask {defaults} />{/if}
  {#if !tasks.length}<p class="muted">{empty}</p>{/if}
</div>
