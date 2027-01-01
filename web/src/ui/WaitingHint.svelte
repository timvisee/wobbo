<script lang="ts">
  // Mentions tasks that are left out, so that those are never a surprise.
  import type { Project } from '../lib/types'
  import { changeView } from '../lib/view.svelte'
  import type { Page } from '../lib/views'
  import Icon from './Icon.svelte'

  let { count, others = 0, page, project }: { count: number; /** How many are left out for being assigned to someone else. */ others?: number; page: Page; project?: Project } = $props()
</script>

{#if count}
  <button type="button" class="small muted" title="Show waiting tasks" onclick={() => changeView(page, { waiting: true }, project)}><Icon name="wait" size={15} />{count} waiting</button>
{/if}
{#if others}
  <button type="button" class="small muted" title="Show tasks of others" onclick={() => changeView(page, { others: true }, project)}><Icon name="users" size={15} />{others} for others</button>
{/if}

<style>
  button { display: inline-flex; align-items: center; gap: 7px; margin: 10px 10px 0 0; padding: 5px 9px 5px 3px; border-radius: 7px; }
  @media (hover: none) { button { min-height: 40px; } }
  button:hover { color: var(--text); background: var(--bg-hover); }
</style>
