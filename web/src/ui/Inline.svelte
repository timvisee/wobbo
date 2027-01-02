<script lang="ts">
  // Text within a line, in which addresses and Markdown work.
  import { inlineOf, nameOf, shortUrl, type Inline } from '../lib/prose'
  import { isPage, taskIn } from '../lib/references'
  import { openTask } from '../lib/router.svelte'
  import { mentioned as findTask, store } from '../lib/store.svelte'

  let { text, name = false }: { text: string; /** Of a task, in which one that is gone is just text. */ name?: boolean } = $props()
  const parts = $derived(inlineOf(text))
  /** Another task opens right here, unless this is for guests. */
  const other = (url: string) => (store.user ? taskIn(url) : undefined)
  function open(event: MouseEvent, id: string) {
    if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
    event.preventDefault()
    event.stopPropagation()
    openTask(id)
  }
</script>

{#snippet show(parts: Inline[])}{#each parts as part}{#if part.kind === 'text'}{part.text}{:else if part.kind === 'code'}<code>{part.text}</code>{:else if part.kind === 'bold'}<strong>{@render show(part.parts)}</strong>{:else if part.kind === 'italic'}<em>{@render show(part.parts)}</em>{:else if part.kind === 'struck'}<s>{@render show(part.parts)}</s>{:else if name && taskIn(part.url) && !(other(part.url) && findTask(taskIn(part.url)!))}{#if part.parts}{@render show(part.parts)}{:else}{shortUrl(part.url)}{/if}{:else if other(part.url)}{const id = $derived(other(part.url)!)}{const task = $derived(findTask(id))}<a href={part.url} class={{ done: task?.completed_at, mention: task, low: !name }} title={task ? 'Open this task' : undefined} draggable="false" onclick={(event) => open(event, id)}>{#if task}{nameOf(task)}{:else if part.parts}{@render show(part.parts)}{:else}{shortUrl(part.url)}{/if}</a>{:else}<a href={part.url} title={part.parts || shortUrl(part.url) !== part.url ? part.url : undefined} target={store.user && isPage(part.url) ? undefined : '_blank'} rel="noopener noreferrer" draggable="false">{#if part.parts}{@render show(part.parts)}{:else}{shortUrl(part.url)}{/if}</a>{/if}{/each}{/snippet}

{@render show(parts)}

<style>
  a { color: var(--accent); text-decoration: underline; }
  .done { text-decoration: line-through; }
  /* Like a task in a list. It wraps along with the text around it. */
  .mention {
    padding: 0.08em 0.5em 0.1em 0.4em; border-radius: 0.6em; background: color-mix(in srgb, var(--accent) 13%, transparent); color: color-mix(in srgb, var(--accent) 75%, var(--text));
    font-weight: 500; text-decoration: none; box-decoration-break: clone; -webkit-box-decoration-break: clone;
  }
  /* Lines of a description are closer together. */
  .low { padding-block: 0.01em 0.02em; }
  .mention::before { content: ''; display: inline-block; width: 0.62em; height: 0.62em; margin-right: 0.35em; border: 0.11em solid currentColor; border-radius: 50%; vertical-align: 0.04em; }
  .mention.done { color: var(--muted); background: var(--bg-hover); text-decoration: line-through; }
  .mention.done::before { background: currentColor; }
  @media (hover: hover) { .mention:hover { background: color-mix(in srgb, var(--accent) 24%, transparent); } }
  strong { font-weight: 650; }
  code { padding: 0.1em 0.35em; border-radius: 5px; background: var(--bg-hover); font: 0.9em ui-monospace, 'JetBrains Mono Variable', monospace; overflow-wrap: anywhere; }
</style>
