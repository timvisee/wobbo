<script lang="ts">
  import { tick, type Snippet } from 'svelte'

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
    /** Without a button, for what opens in another way. */
    hidden?: boolean
  }
  let { class: className = 'icon-btn', label, button, children, open = $bindable(false), at = $bindable(), hidden = false }: Props = $props()

  let anchor: HTMLButtonElement
  /** Whether it was open when a press started, which already closes it. */
  let wasOpen = false
  let shown: HTMLElement | undefined

  function toggle() {
    at = undefined
    open = !open && !wasOpen
    wasOpen = false
  }

  function show(panel: HTMLElement) {
    // Keep drag and drop on surrounding items from reacting.
    const stop = (event: Event) => event.stopPropagation()
    for (const type of ['mousedown', 'touchstart']) panel.addEventListener(type, stop)
    shown = panel
    panel.showPopover()
    const place = () => {
      // Closed in the meantime.
      if (!panel.isConnected) return
      const rect = at ? new DOMRect(at.x, at.y, 0, 0) : anchor.getBoundingClientRect()
      const { offsetWidth: width, offsetHeight: height } = panel
      // Some keyboards on screen cover the page, others make it smaller.
      const room = innerHeight - (parseFloat(getComputedStyle(document.body).getPropertyValue('--keyboard')) || 0)
      const below = rect.bottom + 4 + height <= room - 8
      const top = below ? rect.bottom + 4 : Math.max(8, Math.min(rect.top - height - 4, room - height - 8))
      panel.style.top = `${top}px`
      // It comes out of the button, also when it's above that.
      panel.classList.toggle('above', !below)
      panel.style.left = `${Math.max(8, Math.min(rect.left, innerWidth - width - 8))}px`
    }
    place()
    // After what else listens to the keyboard. And moving it can change its size, which
    // browsers report as an error when that's done while they tell about sizes.
    const later = () => requestAnimationFrame(place)
    const observer = new ResizeObserver(later)
    observer.observe(panel)
    addEventListener('resize', later)
    addEventListener('pointerdown', onoutside, true)
    visualViewport?.addEventListener('resize', later)
    enter(panel)
    return () => {
      observer.disconnect()
      removeEventListener('resize', later)
      removeEventListener('pointerdown', onoutside, true)
      visualViewport?.removeEventListener('resize', later)
    }
  }

  /** A tap next to it only closes it, rather than also doing what is below the finger. */
  function onoutside({ pointerType, target }: PointerEvent) {
    if (pointerType !== 'touch' || !(target instanceof Element) || anchor.contains(target) || target.closest('[popover]')) return
    // Pressing comes along with the click, and would start typing in a field.
    const names = ['mousedown', 'click']
    const ignore = (event: Event) => {
      event.preventDefault()
      event.stopPropagation()
    }
    const done = () => {
      for (const name of names) removeEventListener(name, ignore, true)
      removeEventListener('pointerdown', done, true)
    }
    for (const name of names) addEventListener(name, ignore, true)
    // Until the next tap, or when this turns out to be something else.
    setTimeout(() => addEventListener('pointerdown', done, true))
    addEventListener('pointerup', () => setTimeout(done, 400), { once: true })
    addEventListener('pointercancel', done, { once: true })
  }

  /** Continue from here with the keyboard. */
  function enter(panel: HTMLElement) {
    const first = panel.querySelector<HTMLElement>('[data-autofocus], .menu button, .menu a')
    // Not in a text field on a touch screen, as the keyboard would cover the rest.
    const typing = first?.matches('input') && matchMedia('(hover: none)').matches
    ;(typing || !first ? panel : first).focus({ preventScroll: true })
  }
  /** An option can replace the menu with the next one, along with what had the focus. */
  async function onclick() {
    await tick()
    if (open && shown?.isConnected && document.activeElement === document.body) enter(shown)
  }
  /** Going on with Tab leaves it. */
  function onfocusout({ relatedTarget }: FocusEvent) {
    if (relatedTarget instanceof Node && relatedTarget !== anchor && !shown?.contains(relatedTarget)) shown?.hidePopover()
  }

  function onToggle(event: ToggleEvent) {
    if (event.newState !== 'closed') return
    open = false
  }

  /** Move through the options of a menu with the arrow keys, Home and End. */
  function onkeydown(event: KeyboardEvent) {
    const { key } = event
    if (event.defaultPrevented || event.altKey || !['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(key)) return
    const target = event.target as Element
    if (target.matches('select, textarea, [type=time], [type=date]') || (target.matches('input') && !key.startsWith('Arrow'))) return
    const panel = event.currentTarget as HTMLElement
    const options = [...panel.querySelectorAll<HTMLElement>('.menu button, .menu a, .menu input')]
    if (!options.length) return
    event.preventDefault()
    const index = options.indexOf(document.activeElement as HTMLElement)
    const next = key === 'Home' ? 0 : key === 'End' ? -1 : key === 'ArrowDown' ? index + 1 : index < 0 ? -1 : index - 1
    options.at(next % options.length)?.focus()
  }
</script>

<button type="button" class={hidden ? 'visually-hidden' : className} tabindex={hidden ? -1 : undefined} aria-hidden={hidden || undefined} bind:this={anchor} onpointerdown={() => (wasOpen = open)} onclick={toggle} aria-label={label} title={label} aria-expanded={open}>
  {@render button()}
</button>
{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
  <div popover="auto" class="panel" role="group" tabindex="-1" aria-label={label} ontoggle={onToggle} {onkeydown} {onclick} {onfocusout} {@attach show}>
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
    max-height: calc(100dvh - var(--keyboard, 0px) - 16px);
    outline: none;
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
  .panel:global(.above) { --from: 5px; }
  @keyframes appear { from { opacity: 0; transform: translateY(var(--from, -5px)); } }
</style>
