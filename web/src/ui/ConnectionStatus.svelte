<script lang="ts">
  import { copy } from '../lib/clipboard'
  import { dismissNotice, notices } from '../lib/notices.svelte'
  import { remembered, store } from '../lib/store.svelte'
  import { connection, skipStuck } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  const own = $derived(notices.all.filter(({ user }) => user === store.user?.id))
  /** The last announcement that was dismissed. */
  const seen = remembered<string>('announcement', '')
  const waiting = $derived(connection.waiting === 1 ? '1 change is' : `${connection.waiting} changes are`)
</script>

<div role="status">
  {#if !connection.online}
    <p>
      <Icon name="offline" size={16} /><span><strong>Offline.</strong>
      {#if connection.waiting}
        {#if connection.unsaved}{waiting} waiting. Keep this page open, as your browser can’t store them.{:else}{waiting} saved on this device and will sync later.{/if}
      {:else}
        You can keep working, changes will sync later.
      {/if}</span>
    </p>
  {:else if connection.closed || store.server.maintenance}
    <p class="trouble">
      <Icon name="lock" size={16} /><span><strong>Maintenance.</strong> Only administrators can use this now, and only the <a href="/admin/maintenance">administration</a> can make changes.
      {#if connection.waiting}{waiting} saved on this device until then.{/if}</span>
    </p>
  {:else if connection.stuck}
    <p class="trouble">
      <Icon name="offline" size={16} /><span><strong>The server has a problem.</strong> {waiting} saved on this device, and sent again soon.
      {#if connection.stuck.attempts > 3}<button type="button" class="link" onclick={() => confirm('Give up on this change, to get on with the rest?') && skipStuck()}>Skip {connection.stuck.change.name ? `“${connection.stuck.change.name.slice(0, 60)}”` : 'this change'}</button>{/if}</span>
    </p>
  {/if}
  {#if store.server.announcement && store.server.announcement !== seen.value}
    <p class="announcement">
      <Icon name="bell" size={16} /><span>{store.server.announcement}</span>
      <button type="button" aria-label="Dismiss" onclick={() => (seen.value = store.server.announcement)}><Icon name="close" size={15} /></button>
    </p>
  {/if}
  {#each own as { id, text, content } (id)}
    <p class="notice">
      <span>{text}</span>
      {#if content}<button type="button" class="link" onclick={async () => toast((await copy(content)) ? 'Copied' : 'Your browser refused to copy it')}>Copy text</button>{/if}
      <button type="button" aria-label="Dismiss" onclick={() => dismissNotice(id)}><Icon name="close" size={15} /></button>
    </p>
  {/each}
</div>

<style>
  div { position: sticky; top: 0; z-index: 4; max-height: 40vh; overflow-y: auto; }
  p { display: flex; justify-content: center; gap: 8px; padding: 6px 14px; font-size: 13px; background: var(--accent-soft); overflow-wrap: anywhere; }
  .trouble { background: color-mix(in srgb, var(--soon) 18%, var(--bg)); }
  .notice { align-items: center; gap: 12px; background: color-mix(in srgb, var(--danger) 13%, var(--bg)); }
  .announcement span { white-space: pre-wrap; }
  a { font-weight: 600; text-decoration: underline; }
  button { flex: none; }
  span button { font-weight: 600; }
</style>
