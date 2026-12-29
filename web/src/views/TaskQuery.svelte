<script lang="ts">
  // Tasks across projects, for labels and assigned tasks.
  import type { Snippet } from 'svelte'
  import { isWaiting } from '../lib/store.svelte'
  import { viewOf } from '../lib/view.svelte'
  import type { Page } from '../lib/views'
  import type { Task } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import type { Defaults } from '../ui/TaskEditor.svelte'
  import Empty from '../ui/Empty.svelte'
  import type { IconName } from '../ui/Icon.svelte'
  import TaskGroups from '../ui/TaskGroups.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let { page, title, tasks, defaults, icon, empty, actions }: { page: Page; title: string; tasks: Task[]; defaults?: Defaults; icon: IconName; empty: string; actions?: Snippet } = $props()

  const view = $derived(viewOf(page))
  const shown = $derived(view.waiting ? tasks : tasks.filter((task) => !isWaiting(task)))
</script>

<div class="page">
  <header><h1>{title}</h1><ViewMenu {page} />{@render actions?.()}</header>
  <TaskGroups tasks={shown} {view} />
  {#if defaults}<AddTask {defaults} />{/if}
  <WaitingHint {page} count={tasks.length - shown.length} />
  {#if !tasks.length}<Empty {icon} title={page === 'waiting' ? 'Nothing is waiting' : page === 'assigned' ? 'Nothing assigned to you' : 'Nothing here'} text={empty} />{/if}
</div>
