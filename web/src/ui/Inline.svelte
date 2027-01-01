<script lang="ts">
  // Text within a line, in which addresses and Markdown work.
  import { inlineOf, shortUrl, type Inline } from '../lib/prose'

  let { text }: { text: string } = $props()
  const parts = $derived(inlineOf(text))
</script>

{#snippet show(parts: Inline[])}{#each parts as part}{#if part.kind === 'text'}{part.text}{:else if part.kind === 'code'}<code>{part.text}</code>{:else if part.kind === 'bold'}<strong>{@render show(part.parts)}</strong>{:else if part.kind === 'italic'}<em>{@render show(part.parts)}</em>{:else if part.kind === 'struck'}<s>{@render show(part.parts)}</s>{:else}<a href={part.url} title={part.parts || shortUrl(part.url) !== part.url ? part.url : undefined} target="_blank" rel="noopener noreferrer" draggable="false">{#if part.parts}{@render show(part.parts)}{:else}{shortUrl(part.url)}{/if}</a>{/if}{/each}{/snippet}

{@render show(parts)}

<style>
  a { color: var(--accent); text-decoration: underline; }
  strong { font-weight: 650; }
  code { padding: 0.1em 0.35em; border-radius: 5px; background: var(--bg-hover); font: 0.9em ui-monospace, 'JetBrains Mono Variable', monospace; overflow-wrap: anywhere; }
</style>
