<script lang="ts">
  // A list that starts short, so that what comes after it stays within reach.
  import type { ComponentProps } from 'svelte'
  import TaskList from './TaskList.svelte'

  let { tasks, most = 5, ...rest }: { most?: number } & ComponentProps<typeof TaskList> = $props()

  let all = $state(false)
  // A few more don't make it long, and are easier to show than to hide.
  const shown = $derived(all || tasks.length <= most + 3 ? tasks : tasks.slice(0, most))
</script>

<TaskList tasks={shown} {...rest} />
{#if shown.length < tasks.length}
  <button type="button" class="link small" onclick={() => (all = true)}>Show {tasks.length - shown.length} more</button>
{:else if all && tasks.length > most + 3}
  <button type="button" class="link small" onclick={() => (all = false)}>Show less</button>
{/if}

<style>
  button { padding: 8px 2px; }
</style>
