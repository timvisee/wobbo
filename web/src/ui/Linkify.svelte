<script lang="ts">
  // What someone wrote, with links and Markdown. See lib/prose.ts for what that does.
  import { blocksOf, plainOf } from '../lib/prose'
  import Inline from './Inline.svelte'

  interface Props {
    text: string
    /** Makes checkboxes work. Called with the line that it is on. */
    ontoggle?: (line: number) => void
  }
  let { text, ontoggle }: Props = $props()
  const blocks = $derived(blocksOf(text))
</script>

<!-- All of these are spans, as this can be inside of a paragraph. -->
{#each blocks as block}{#if block.kind === 'text'}{#if blocks.length === 1}<Inline text={block.text} />{:else}<span class="lines"><Inline text={block.text} />{'\n'}</span>{/if}{:else if block.kind === 'item'}<span class={['item', { done: block.done }]} style:--depth={block.depth}>
      {#if block.done === undefined}<span class="marker">{block.marker}</span>
      {:else}<!-- svelte-ignore a11y_no_noninteractive_element_interactions --><label class="box" onmousedown={(event) => event.preventDefault()}><input type="checkbox" checked={block.done} disabled={!ontoggle} aria-label={plainOf(block.text)} onclick={() => ontoggle?.(block.line)} /></label>{/if}
      <span class="text"><Inline text={block.text} /></span>
    </span>{:else if block.kind === 'heading'}<span class={['heading', { big: block.level === 1, small: block.level > 2 }]} role="heading" aria-level={Math.min(6, block.level + 2)}><Inline text={block.text} /></span>{:else if block.kind === 'quote'}<span class="quote" role="blockquote"><Inline text={block.text} /></span>{:else if block.kind === 'code'}<code class="code">{block.text}</code>{:else}<span class="rule" role="separator"></span>{/if}{/each}

<style>
  .lines, .heading, .quote, .text { unicode-bidi: plaintext; }
  .lines { display: block; }
  .heading { display: block; margin: 0.5em 0 0.15em; font-size: 1.12em; font-weight: 650; line-height: 1.3; white-space: normal; }
  .heading.big { font-size: 1.28em; }
  .heading.small { font-size: 1em; }
  .heading:first-child { margin-top: 0; }
  .quote { display: block; margin: 0.3em 0; padding-left: 11px; border-left: 3px solid var(--line); color: var(--muted); }
  .code { display: block; margin: 0.4em 0; padding: 9px 11px; border-radius: 8px; background: var(--bg-hover); font: 0.88em/1.5 ui-monospace, 'JetBrains Mono Variable', monospace; white-space: pre; overflow-x: auto; overflow-wrap: normal; }
  .rule { display: block; margin: 0.7em 0; border-top: 1px solid var(--line); }
  /* Lines that don't fit continue next to the marker. */
  .item { display: flex; gap: 7px; padding-left: calc(var(--depth) * 18px + 2px); white-space: normal; }
  .marker { flex: none; min-width: 9px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .text { min-width: 0; white-space: pre-wrap; }
  .done .text { color: var(--muted); text-decoration: line-through; }
  .box { display: flex; flex: none; align-self: flex-start; }
  input { flex: none; width: 15px; height: 15px; margin: 0.25em 0 0; accent-color: var(--accent); }
  input:disabled { opacity: 1; }
  /* Room for a finger, also next to it. */
  @media (hover: none) { .item:has(.box) { padding-block: 4px; } .box { margin: -6px -7px -6px -12px; padding: 6px 7px 6px 12px; } input { width: 18px; height: 18px; margin-top: 0.1em; } }
</style>
