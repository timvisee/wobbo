<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    /** Class of the button. */
    class?: string
    label?: string
    /** Content of the button. */
    button: Snippet
    children: Snippet<[close: () => void]>
    open?: boolean
    /** Where to open, instead of at the button. */
    at?: { x: number; y: number }
  }
  let { class: className = 'icon-btn', label, button, children, open = $bindable(false), at = $bindable() }: Props = $props()

  let anchor: HTMLButtonElement
  let closedAt = 0
  let shown: HTMLElement | undefined

  function toggle() {
    at = undefined
    // Clicking the button while open already closes the popover.
    if (Date.now() - closedAt > 250) open = !open
  }

  function show(panel: HTMLElement) {
    // Keep drag and drop on surrounding items from reacting.
    const stop = (event: Event) => event.stopPropagation()
    for (const type of ['mousedown', 'touchstart']) panel.addEventListener(type, stop)
    shown = panel
    panel.showPopover()
    const place = () => {
      const rect = at ? new DOMRect(at.x, at.y, 0, 0) : anchor.getBoundingClientRect()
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

  /** Move through the options of a menu with the arrow keys. */
  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return
    if ((event.target as Element).matches('select, [type=time]')) return
    const panel = event.currentTarget as HTMLElement
    const options = [...panel.querySelectorAll<HTMLElement>('.menu button, .menu a, .menu input')]
    if (!options.length) return
    event.preventDefault()
    const index = options.indexOf(document.activeElement as HTMLElement)
    const next = event.key === 'ArrowDown' ? index + 1 : index < 0 ? -1 : index - 1
    options.at(next % options.length)?.focus()
  }
</script>

<button type="button" class={className} bind:this={anchor} onclick={toggle} aria-label={label} title={label} aria-expanded={open}>
  {@render button()}
</button>
{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div popover="auto" class="panel" ontoggle={onToggle} {onkeydown} {@attach show}>
    <!-- Rather than just removing it, which would lose the keyboard focus. -->
    {@render children(() => shown?.hidePopover())}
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
    border-radius: 12px;
    box-shadow: var(--shadow);
    cursor: default;
    font-weight: 400;
    font-size: 14px;
    animation: appear 0.12s ease-out;
  }
  @keyframes appear { from { opacity: 0; transform: translateY(-5px); } }
</style>
