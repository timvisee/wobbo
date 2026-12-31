<script lang="ts">
  // Offers to continue in the Android app.
  import { appBar, appChoice, openInApp } from '../lib/app-link.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  function always() {
    appChoice.value = 'always'
    openInApp()
  }
  function dismiss() {
    const before = appChoice.value
    appChoice.value = 'never'
    toast('This won’t ask again. You can change that in the settings.', { action: { label: 'Undo', run: () => (appChoice.value = before) } })
  }
</script>

{#if appBar.shown}
  <div role="region" aria-label="Wobbo app">
    <button type="button" class="link" onclick={openInApp}>Open in the app</button>
    {#if appBar.offersAlways}<button type="button" class="link" onclick={always}>Always</button>{/if}
    <button type="button" class="close" aria-label="Don’t ask again" onclick={dismiss}><Icon name="close" size={16} /></button>
  </div>
{/if}

<style>
  div { display: flex; align-items: center; gap: 4px; min-height: 44px; padding-left: 8px; font-size: 14px; background: var(--accent-soft); }
  button { min-height: 44px; padding: 0 10px; font-weight: 600; touch-action: manipulation; }
  .close { display: grid; place-items: center; min-width: 48px; margin-left: auto; }
</style>
