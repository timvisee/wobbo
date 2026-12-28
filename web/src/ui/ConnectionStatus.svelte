<script lang="ts">
  import { connection } from '../lib/sync.svelte'
  import Icon from './Icon.svelte'
</script>

<div role="status">
  {#if !connection.online}
    <p>
      <Icon name="offline" size={16} /><span><strong>Offline.</strong>
      {#if connection.waiting}
        {connection.waiting} {connection.waiting === 1 ? 'change is' : 'changes are'} saved on this device and will sync later.
      {:else}
        You can keep working, changes will sync later.
      {/if}</span>
    </p>
  {/if}
</div>

<style>
  div { position: sticky; top: 0; z-index: 4; }
  p { display: flex; justify-content: center; gap: 8px; padding: 6px 14px; font-size: 13px; background: var(--accent-soft); }
</style>
