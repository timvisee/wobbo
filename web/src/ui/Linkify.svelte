<script lang="ts">
  // Plain text, in which links work and lists look like one.
  import { blocksOf, shortUrl } from '../lib/prose'

  interface Props {
    text: string
    /** Makes checkboxes work. Called with the line that it is on. */
    ontoggle?: (line: number) => void
  }
  let { text, ontoggle }: Props = $props()
  const blocks = $derived(blocksOf(text))
</script>

{#snippet linked(text: string)}
  <!-- Odd parts are the URLs. -->
  {#each text.split(/(https?:\/\/[^\s<>"]*[^\s<>".,;:!?)\]'])/g) as part, i}{#if i % 2}<a href={part} title={shortUrl(part) === part ? undefined : part} target="_blank" rel="noopener noreferrer">{shortUrl(part)}</a>{:else}{part}{/if}{/each}
{/snippet}

{#if blocks.length === 1 && blocks[0].kind === 'text'}{@render linked(text)}{:else}{#each blocks as block}{#if block.kind === 'text'}<span class="lines">{@render linked(block.text)}{'\n'}</span>{:else}<span class={['item', { done: block.done }]} style:--depth={block.depth}>
      {#if block.done === undefined}<span class="marker">{block.marker}</span>
      {:else}<input type="checkbox" checked={block.done} disabled={!ontoggle} aria-label={block.text} onclick={() => ontoggle?.(block.line)} />{/if}
      <span class="text">{@render linked(block.text)}</span>
    </span>{/if}{/each}{/if}

<style>
  .lines { display: block; }
  /* Lines that don't fit continue next to the marker. */
  .item { display: flex; gap: 7px; padding-left: calc(var(--depth) * 18px + 2px); white-space: normal; }
  .marker { flex: none; min-width: 9px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .text { min-width: 0; white-space: pre-wrap; }
  .done .text { color: var(--muted); text-decoration: line-through; }
  input { flex: none; width: 15px; height: 15px; margin: 0.25em 0 0; accent-color: var(--accent); }
  input:disabled { opacity: 1; }
</style>
