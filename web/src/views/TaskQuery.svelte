<script lang="ts">
  // Tasks across projects, for labels and assigned tasks.
  import type { Snippet } from 'svelte'
  import { byDate } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import type { Defaults } from '../ui/TaskEditor.svelte'
  import Empty from '../ui/Empty.svelte'
  import type { IconName } from '../ui/Icon.svelte'
  import TaskList from '../ui/TaskList.svelte'

  let { title, tasks, defaults, icon, empty, actions }: { title: string; tasks: Task[]; defaults?: Defaults; icon: IconName; empty: string; actions?: Snippet } = $props()
</script>

<div class="page">
  <header><h1>{title}</h1>{@render actions?.()}</header>
  <TaskList tasks={tasks.toSorted(byDate)} showProject />
  {#if defaults}<AddTask {defaults} />{/if}
  {#if !tasks.length}<Empty {icon} title="Nothing here" text={empty} />{/if}
</div>
