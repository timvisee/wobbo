<script lang="ts">
  import type { Project } from '../lib/types'
  import Icon from './Icon.svelte'

  let { value, onpick }: { value: Project['layout']; onpick: (layout: Project['layout']) => void } = $props()
  const layouts = [['list', 'List'], ['board', 'Board']] as const
</script>

<div role="group" aria-label="Layout">
  {#each layouts as [layout, name] (layout)}
    <button type="button" aria-pressed={value === layout} onclick={() => onpick(layout)}><Icon name={layout} size={18} />{name}</button>
  {/each}
</div>

<style>
  div { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  button { display: grid; justify-items: center; gap: 2px; padding: 8px; border: 1px solid var(--line); border-radius: 9px; font-size: 13px; font-weight: 600; }
  button:hover { background: var(--bg-hover); }
  [aria-pressed='true'] { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb, var(--accent) 9%, transparent); }
</style>
