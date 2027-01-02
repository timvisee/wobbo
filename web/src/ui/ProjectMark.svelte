<script lang="ts">
  import { lookOf } from '../lib/looks.svelte'
  import { color } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'

  /** `small` is for next to small text. */
  let { project, small = false }: { project: Project; small?: boolean } = $props()
  const emoji = $derived(lookOf(project)?.emoji)
</script>

{#if emoji}<span class={['emoji', { small }]} aria-hidden="true">{emoji}</span>{:else}<span class={['dot', { small }]} style:background={color(project.color)}></span>{/if}

<style>
  .dot { margin: 0 4px; }
  .dot.small { width: 8px; height: 8px; margin: 0; }
  /* As wide as the icons above. */
  .emoji { flex: none; width: 18px; font-size: 14px; line-height: 1; text-align: center; white-space: nowrap; }
  .emoji.small { width: auto; font-size: 12px; }
</style>
