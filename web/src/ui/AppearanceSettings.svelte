<script lang="ts">
  import { savedLook } from '../lib/appearance.svelte'
  import AppearanceDialog from './AppearanceDialog.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  let open = $state(false)
  const changed = $derived(Object.keys(savedLook()).length > 0)
</script>

<div class="setting">
  <span><strong>Advanced</strong><span class="muted small">{changed ? 'Customized' : 'Your own colors, font, spacing and more'}</span></span>
  <button type="button" class="btn" onclick={() => (open = true)}><Icon name="palette" size={16} />Customize…</button>
</div>
{#if open}<Modal title="Appearance" onclose={() => (open = false)} width={960} full><AppearanceDialog /></Modal>{/if}

<style>
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 20px; min-height: 58px; padding: 9px 0; }
  strong { display: block; font-weight: 500; }
  .btn { display: flex; align-items: center; gap: 7px; flex: none; }
</style>
