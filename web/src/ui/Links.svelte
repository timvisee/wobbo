<script lang="ts">
  // Text on one line, in which addresses work.
  import { partsOf, shortUrl } from '../lib/prose'

  let { text }: { text: string } = $props()
</script>

{#each partsOf(text) as part, i}{#if i % 2}<a href={part} title={shortUrl(part) === part ? undefined : part} target="_blank" rel="noopener noreferrer" draggable="false">{shortUrl(part)}</a>{:else}{part}{/if}{/each}

<style>
  a { color: var(--accent); text-decoration: underline; }
</style>
