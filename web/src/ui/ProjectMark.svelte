<script lang="ts">
  import { lookOf } from '../lib/looks.svelte'
  import { color } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'

  let { project }: { project: Project } = $props()
  const emoji = $derived(lookOf(project)?.emoji)
</script>

{#if emoji}<span class="emoji" aria-hidden="true">{emoji}</span>{:else}<span class="dot" style:background={color(project.color)}></span>{/if}

<style>
  .dot { margin: 0 4px; }
  /* As wide as the icons above. */
  .emoji { flex: none; width: 18px; font-size: 14px; line-height: 1; text-align: center; white-space: nowrap; }
</style>
