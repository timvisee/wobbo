<script lang="ts">
  // An "Add task" button that turns into an editor in place.
  import { tick } from 'svelte'
  import Icon from './Icon.svelte'
  import TaskEditor, { type Defaults } from './TaskEditor.svelte'

  interface Props { defaults: Defaults; label?: string; small?: boolean }
  let { defaults, label = 'Add task', small = false }: Props = $props()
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
  <div class="editor" {@attach follow}><TaskEditor defaults={{ ...defaults, ...unfinished }} onclose={close} onunfinished={(text, description) => (unfinished = { text, description })} /></div>
{:else}
  <button type="button" class={{ small }} bind:this={button} onclick={() => (open = true)}><Icon name="plus" size={small ? 15 : 18} />{label}</button>
{/if}

<style>
  button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 2px; color: var(--muted); }
  /* Within, as a column of a board cuts off what is outside of it. */
  button:focus-visible { outline-offset: -2px; }
  button:hover { color: var(--accent); }
  /* Inside, as what is around it can cut off the rest. */
  button:focus-visible { outline-offset: -2px; border-radius: 6px; }
  .small { width: auto; gap: 6px; margin-inline: -6px; padding: 4px 6px; }
  .editor { margin: 8px 0; }
  @media (hover: none) { button, .small { padding-block: 10px; } }
</style>
