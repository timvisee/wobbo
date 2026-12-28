<script lang="ts">
  import { fly } from 'svelte/transition'
  import { dismiss, toasts } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  // Shown in the top layer, above dialogs. Raised again for every new message,
  // as a dialog may have been opened since.
  const raise = (element: HTMLElement) => {
    if (toasts.length) {
      element.hidePopover()
      element.showPopover()
    }
  }
</script>

<div class="toasts" popover="manual" role="status" {@attach raise}>
  {#each toasts as toast (toast.id)}
    <div class={['toast', { error: toast.error }]} in:fly={{ y: 20, duration: 150 }}>
      <span>{toast.text}</span>
      {#if toast.action}<button type="button" class="action" onclick={() => { toast.action?.run(); dismiss(toast.id) }}>{toast.action.label}</button>{/if}
      <button type="button" aria-label="Dismiss" onclick={() => dismiss(toast.id)}><Icon name="close" size={15} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; inset: auto auto 18px 18px; margin: 0; padding: 0; border: 0; background: none; overflow: visible; }
  .toasts:popover-open { display: grid; gap: 8px; justify-items: start; }
  .toast { display: flex; align-items: center; gap: 14px; padding: 10px 14px; border-radius: 9px; background: var(--bg-toast); color: #f2f6f4; box-shadow: var(--shadow); font-size: 14px; max-width: calc(100vw - 36px); }
  .toast.error { background: #8f2829; }
  @media (max-width: 760px) { .toasts { inset: auto 12px calc(74px + env(safe-area-inset-bottom)) 12px; } .toasts:popover-open { justify-items: center; } }
  .action { color: oklch(0.83 0.09 var(--hue)); font-weight: 700; }
</style>
