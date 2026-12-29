<script lang="ts">
  import { ask } from '../../lib/admin'
  import { formatMoment } from '../../lib/dates'
  import Empty from '../Empty.svelte'

  interface Entry { id: string; at: number; user_name: string; action: string }
  let entries = $state.raw<Entry[]>()
  void ask<Entry[]>('GET', '/admin/log').then((result) => (entries = result))
</script>

{#if entries?.length}
  <p class="muted small">What administrators did, the latest first.</p>
  <table>
    <thead><tr><th>When</th><th>Who</th><th>What</th></tr></thead>
    <tbody>
      {#each entries as { id, at, user_name, action } (id)}
        <tr><td class="muted">{formatMoment(at)}</td><td>{user_name}</td><td>{action}</td></tr>
      {/each}
    </tbody>
  </table>
{:else if entries}
  <Empty icon="shield" title="Nothing happened yet" text="Changes to settings, accounts and backups are listed here." />
{/if}

<style>
  table { width: 100%; margin-top: 12px; border-collapse: collapse; font-size: 14.5px; }
  th { text-align: left; font-size: 13px; color: var(--muted); }
  th, td { padding: 8px 18px 8px 0; border-bottom: 1px solid var(--line-soft); vertical-align: top; overflow-wrap: anywhere; }
  td:first-child { white-space: nowrap; }
  @media (max-width: 760px) { td:first-child { white-space: normal; } th, td { padding-right: 10px; } }
</style>
