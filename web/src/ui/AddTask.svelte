<script lang="ts">
  // An "Add task" button that turns into an editor in place.
  import { onDestroy, tick } from 'svelte'
  import { offerUnfinished } from '../lib/unfinished'
  import Icon from './Icon.svelte'
  import TaskEditor, { type Defaults } from './TaskEditor.svelte'

  interface Props { defaults: Defaults; label?: string; small?: boolean; /** Easier to hit, below a section on a board. */ large?: boolean }
  let { defaults, label = 'Add task', small = false, large = false }: Props = $props()
  let open = $state(false)
  let button = $state<HTMLElement>()
  /** What was typed when it closed, to continue with. */
  let unfinished = $state<Defaults>({})

  async function close() {
    // The editor hands over what is left when it goes away.
    unfinished = {}
    open = false
    await tick()
    button?.focus({ preventScroll: true })
  }
  let gone = false
  onDestroy(() => (gone = true))
  function onunfinished(draft: Defaults) {
    unfinished = draft
    // Such as by going to another page, after which there is nothing to open again.
    queueMicrotask(() => gone && offerUnfinished(draft))
  }
  /** Tasks that are added push it down. Keep it in view, also when it opens. */
  function follow(element: HTMLElement) {
    const list = (element.parentElement!.closest('.adding') ?? element).previousElementSibling
    if (!list) return
    const observer = new ResizeObserver(() => element.scrollIntoView({ block: 'nearest' }))
    observer.observe(list)
    return () => observer.disconnect()
  }
</script>

{#if open}
  <div class="editor" {@attach follow}><TaskEditor defaults={{ ...defaults, ...unfinished }} onclose={close} {onunfinished} /></div>
{:else}
  <button type="button" class={{ small, large }} bind:this={button} onclick={() => (open = true)}><Icon name="plus" size={small ? 15 : 18} />{label}</button>
{/if}

<style>
  button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 2px; color: var(--muted); }
  /* Within, as a column of a board cuts off what is outside of it. */
  button:focus-visible { outline-offset: -2px; }
  button:hover { color: var(--accent); }
  /* Inside, as what is around it can cut off the rest. */
  button:focus-visible { outline-offset: -2px; border-radius: 6px; }
  .small { width: auto; gap: 6px; margin-inline: -6px; padding: 4px 6px; }
  .large { padding-block: 13px; }
  .editor { margin: 8px 0; }
  @media (hover: none) { button:not(.large) { padding-block: 10px; } }
</style>
