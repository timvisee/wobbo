<script lang="ts">
  import { untrack } from 'svelte'
  import { copy } from '../lib/clipboard'
  import { dismissNotice, dismissNotices, notices } from '../lib/notices.svelte'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { remembered, store } from '../lib/store.svelte'
  import { connection, skipStuck } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import { updates } from '../lib/update.svelte'
  import Icon from './Icon.svelte'

  const own = $derived(notices.all.filter(({ user }) => user === store.user?.id))
  /** The last announcement that was dismissed. */
  const seen = remembered<string>('announcement', '')
  /** Only administrators get these. Dismissing them lasts until there is another. */
  const problems = $derived(store.server.problems ?? [])
  const problemsKey = $derived(problems.map(({ name, since }) => `${name} ${since}`).join())
  const seenProblems = remembered<string>('problems', '')
  const waiting = $derived(connection.waiting === 1 ? '1 change is' : `${connection.waiting} changes are`)

  type Status = 'offline' | 'closed' | 'stuck' | 'sending' | undefined
  const current = $derived<Status>(!connection.online ? 'offline' : connection.closed || store.server.maintenance ? 'closed' : connection.stuck ? 'stuck' : connection.waiting > connection.held ? 'sending' : undefined)
  // Most of the time the connection is back, or everything is sent, before
  // anyone has to know about it.
  let status = $state<Status>()
  $effect(() => {
    const next = current
    if (!next || untrack(() => status) || next === 'closed' || next === 'stuck' || !navigator.onLine) return void (status = next)
    const timer = setTimeout(() => (status = next), 2000)
    return () => clearTimeout(timer)
  })

  async function skip() {
    const { id, name } = connection.stuck!.change
    const yes = await askFirst({ title: name ? `Skip the change to ${quoted(name)}?` : 'Skip this change?', text: 'It’s lost then, so that the rest can be saved.', button: 'Skip change', danger: true })
    // It may have been saved after all, and then another one is the first in line.
    if (yes && connection.stuck?.change.id === id) skipStuck()
  }
</script>

<div role="status">
  {#if status === 'offline'}
    <p>
      <Icon name="offline" size={16} /><span><strong>Offline.</strong>
      {#if connection.blocked}
        Something between this device and the server asks you to sign in.
        {#if connection.waiting}{waiting} {connection.unsaved ? 'waiting, and your browser can’t store them.' : 'saved on this device.'}{/if}
        <button type="button" class="link" onclick={() => location.reload()}>Open sign-in page</button>
      {:else if connection.waiting}
        {#if connection.unsaved}{waiting} waiting. Keep this page open, as your browser can’t store them.{:else}{waiting} saved on this device and will sync later.{/if}
      {:else}
        You can keep working, changes will sync later.
      {/if}</span>
    </p>
  {:else if status === 'closed'}
    <p class="trouble">
      <Icon name="lock" size={16} /><span><strong>Maintenance.</strong> Only administrators can use this now, and only the <a href="/admin/maintenance">administration</a> can make changes.
      {#if connection.waiting}{waiting} saved on this device until then.{/if}</span>
    </p>
  {:else if status === 'stuck' && connection.stuck}
    <p class="trouble">
      <Icon name="offline" size={16} /><span><strong>The server has a problem.</strong> {waiting} saved on this device, and sent again soon.
      {#if connection.stuck.attempts > 3}<button type="button" class="link" onclick={skip}>Skip {connection.stuck.change.name ? `“${connection.stuck.change.name.slice(0, 60)}”` : 'this change'}</button>{/if}</span>
    </p>
  {:else if status === 'sending'}
    <p>
      <Icon name="repeat" size={16} /><span><strong>Sending.</strong> {waiting}
      {#if connection.unsaved}waiting. Keep this page open, as your browser can’t store them.{:else}saved on this device until then.{/if}</span>
    </p>
  {/if}
  {#if updates.available && !updates.dismissed && !status && !connection.unsaved}
    <p class="announcement">
      <Icon name="repeat" size={16} /><span><strong>There is a new version of Wobbo.</strong> <button type="button" class="link" onclick={() => location.reload()}>Refresh</button></span>
      <button type="button" aria-label="Dismiss" onclick={() => (updates.dismissed = true)}><Icon name="close" size={15} /></button>
    </p>
  {/if}
  {#if problems.length && problemsKey !== seenProblems.value}
    <p class="notice">
      <Icon name="shield" size={16} /><span><strong>{problems[0].title}{problems.length > 1 ? `, and ${problems.length - 1} more` : ''}.</strong> <a href="/admin">See what’s wrong</a></span>
      <button type="button" aria-label="Dismiss" onclick={() => (seenProblems.value = problemsKey)}><Icon name="close" size={15} /></button>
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
  {#if own.length > 2}<p class="notice"><button type="button" class="link" onclick={() => dismissNotices(store.user!.id)}>Dismiss all {own.length} messages</button></p>{/if}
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
