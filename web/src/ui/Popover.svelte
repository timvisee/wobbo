<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    /** Class of the button. */
    class?: string
    label?: string
    /** Content of the button. */
    button: Snippet
    children: Snippet<[close: () => void]>
  }
  let { class: className = 'icon-btn', label, button, children }: Props = $props()

  let anchor: HTMLButtonElement
  let open = $state(false)
  let closedAt = 0

  function toggle() {
    // Clicking the button while open already closes the popover.
    if (Date.now() - closedAt > 250) open = !open
  }

  function show(panel: HTMLElement) {
    // Keep drag and drop on surrounding items from reacting.
    const stop = (event: Event) => event.stopPropagation()
    for (const type of ['mousedown', 'touchstart']) panel.addEventListener(type, stop)
    panel.showPopover()
    const place = () => {
      const rect = anchor.getBoundingClientRect()
      const { offsetWidth: width, offsetHeight: height } = panel
      const below = rect.bottom + 4 + height <= innerHeight - 8
      const top = below ? rect.bottom + 4 : Math.max(8, Math.min(rect.top - height - 4, innerHeight - height - 8))
      panel.style.top = `${top}px`
      panel.style.left = `${Math.max(8, Math.min(rect.left, innerWidth - width - 8))}px`
    }
    place()
    const observer = new ResizeObserver(place)
    observer.observe(panel)
    panel.querySelector<HTMLElement>('[data-autofocus]')?.focus()
    return () => observer.disconnect()
  }

  function onToggle(event: ToggleEvent) {
    if (event.newState !== 'closed') return
    open = false
    closedAt = Date.now()
  }
</script>

<button type="button" class={className} bind:this={anchor} onclick={toggle} aria-label={label} title={label} aria-expanded={open}>
  {@render button()}
</button>
{#if open}
  <div popover="auto" class="panel" ontoggle={onToggle} {@attach show}>
    {@render children(() => (open = false))}
  </div>
{/if}

<style>
  .panel {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: 0;
    max-width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
    overflow: auto;
    background: var(--bg-raised);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: var(--shadow);
    cursor: default;
    font-weight: 400;
    font-size: 14px;
  }
</style>
