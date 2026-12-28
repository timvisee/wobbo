<script lang="ts">
  import { connection } from '../lib/sync.svelte'
</script>

<div role="status">
  {#if !connection.online}
    <p>
      <strong>Offline.</strong>
      {#if connection.waiting}
        {connection.waiting} {connection.waiting === 1 ? 'change is' : 'changes are'} saved on this device and will sync later.
      {:else}
        You can keep working, changes will sync later.
      {/if}
    </p>
  {/if}
</div>

<style>
  div { position: sticky; top: 0; z-index: 4; }
  p { padding: 6px 14px; text-align: center; font-size: 13px; background: var(--accent-soft); }
  @media (max-width: 760px) { p { padding-left: 52px; min-height: 40px; text-align: left; } }
</style>
