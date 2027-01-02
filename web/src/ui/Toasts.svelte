<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion'
  import { fade, fly } from 'svelte/transition'
  import { dismiss, spoken, toasts } from '../lib/toasts.svelte'
  import { resumeKeys } from '../lib/keys'
  import { lettersWork } from '../lib/shortcuts.svelte'
  import { store } from '../lib/store.svelte'
  import Icon from './Icon.svelte'

  /** In the middle, above a bar at the bottom of the page. */
  let { raised = false, selecting = false }: { raised?: boolean; /** Above the bar for what is selected, which is there on phones. */ selecting?: boolean } = $props()

  // Screen readers only notice text that is added to an element they know, so this is
  // there before the first message. Such as when a dialog closes, which brings its own.
  let ready = $state(false)
  $effect(() => {
    const timer = setTimeout(() => (ready = true), 50)
    return () => clearTimeout(timer)
  })
  const shown = $derived(ready ? toasts : toasts.filter(({ heard }) => heard))
  $effect(() => {
    if (ready) for (const toast of shown) toast.heard = true
  })
  /** The button that was pressed is about to go away. */
  const leave = () => {
    (document.activeElement as HTMLElement | null)?.blur()
    void resumeKeys()
  }
  const motion = (duration: number) => (prefersReducedMotion.current ? 0 : duration)

  // Shown in the top layer, above dialogs. Raised again for every new message,
  // as a menu may have been opened since.
  const raise = (element: HTMLElement) => {
    void toasts.length
    if (element.matches(':popover-open')) {
      if (!document.querySelector('[popover]:popover-open:not([role=status])')) return
      element.hidePopover()
    }
    element.showPopover()
  }
</script>

<div class="visually-hidden" aria-live="polite">{spoken.text}</div>
<div class={['toasts', { raised, selecting }]} popover="manual" role="status" aria-atomic="false" {@attach raise}>
  {#each shown as toast (toast.id)}
    <div class={['toast', { error: toast.error }]} in:fly={{ y: 20, duration: motion(150) }} out:fade={{ duration: motion(100) }}>
      {#if toast.icon}<span class="icon"><Icon name={toast.icon} size={13} /></span>{/if}
      <span class="text">{toast.text}</span>
      {#if toast.action}<button type="button" class="action" title={toast.action.label === 'Undo' && store.user ? `Undo (${lettersWork() ? 'z' : 'Ctrl Z'})` : undefined} onclick={() => { toast.action?.run(); dismiss(toast.id); leave() }}>{toast.action.label}</button>{/if}
      <button type="button" class="dismiss" aria-label="Dismiss" onclick={() => { dismiss(toast.id); leave() }}><Icon name="close" size={15} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; inset: auto auto calc(18px + var(--keyboard, 0px)) 18px; margin: 0; padding: 0; border: 0; background: none; overflow: visible; }
  .toasts:popover-open { display: grid; gap: 8px; justify-items: start; }
  .toast { display: flex; align-items: center; gap: 14px; padding: 10px 14px; border-radius: 10px; background: var(--bg-toast); color: #f2f6f4; box-shadow: var(--shadow); font-size: 14px; max-width: calc(100vw - 36px); }
  .toast.error { background: #8f2829; }
  @media (max-width: 760px) { .toasts { inset: auto 12px calc(74px + env(safe-area-inset-bottom) + var(--keyboard, 0px)) 12px; margin-inline: auto; } .toasts:popover-open { justify-items: center; } }
  @media (max-width: 760px) { .toasts.selecting { bottom: calc(136px + env(safe-area-inset-bottom)); } }
  /* There it would cover the buttons, and there are no tabs to stay clear of. */
  @media (max-width: 760px) { :global(dialog) .toasts { inset: calc(60px + env(safe-area-inset-top)) 12px auto; margin-inline: auto; } }
  /* A task has its name at the top, and no buttons at the bottom. */
  @media (max-width: 760px) { :global(dialog.full.bare) .toasts { inset: auto 12px calc(14px + env(safe-area-inset-bottom) + var(--keyboard, 0px)); } }
  .toasts.raised { inset: auto auto calc(126px + env(safe-area-inset-bottom) + var(--keyboard, 0px)) 50%; width: max-content; translate: -50%; }
  .toasts.raised:popover-open { justify-items: center; }
  .text { overflow-wrap: anywhere; }
  .icon { display: grid; place-items: center; flex: none; width: 20px; height: 20px; margin-right: -4px; border-radius: 50%; background: oklch(0.83 0.09 var(--hue)); color: #14201b; animation: pop 0.3s 0.08s ease-out; }
  .dismiss { margin: -5px -7px -5px -6px; padding: 5px; border-radius: 6px; opacity: 0.75; }
  .dismiss:hover { background: rgb(255 255 255 / 0.13); opacity: 1; }
  .action:hover { text-decoration: underline; }
  @media (hover: none) { .dismiss { margin: -11px -13px -11px -11px; padding: 11px; } }
  .action { flex: none; color: oklch(0.83 0.09 var(--hue)); font-weight: 700; }
</style>
