<script lang="ts">
  // Going back to a backup, after telling what happens.
  import { ask, type Backup } from '../../lib/admin'
  import { formatMoment } from '../../lib/dates'
  import { store } from '../../lib/store.svelte'
  import { request, synchronize } from '../../lib/sync.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import Modal from '../Modal.svelte'

  let { backup, onclose }: { backup: Backup; onclose: (restored: boolean) => void } = $props()

  interface Preview {
    accounts: number
    tasks: number
    accounts_now: number
    tasks_now: number
    /** Whether this administrator is one in the backup too. */
    yours: boolean
    needs_password: boolean
  }
  let preview = $state.raw<Preview>()
  let confirmation = $state('')
  let error = $state('')
  let busy = $state(false)
  const email = $derived(store.user?.email ?? '')
  const ready = $derived(preview?.needs_password ? !!confirmation : confirmation.trim().toLowerCase() === email)

  $effect(() => {
    void ask<Preview>('GET', `/admin/backups/${backup.name}/restore`).then((found) => {
      if (found) preview = found
      else onclose(false)
    })
  })

  async function restore(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    // This can also end up on the page to sign in, as who is signed in comes from the backup.
    const done = await request('POST', `/admin/backups/${backup.name}/restore`, preview!.needs_password ? { password: confirmation } : { email: confirmation }, (failure) => (error = failure.message))
    busy = false
    if (!done) return
    toast(`Everything is as it was at ${formatMoment(backup.at)}`)
    onclose(true)
    void synchronize()
  }
</script>

{#if preview}
  <Modal title="Restore this backup?" onclose={() => { if (!busy) onclose(false) }}>
    <form onsubmit={restore}>
      <p>Everything goes back to how it was at <strong>{formatMoment(backup.at)}</strong>, for everyone on this server.</p>
      <table>
        <thead><tr><td></td><th scope="col">Now</th><th scope="col">In the backup</th></tr></thead>
        <tbody>
          <tr><th scope="row">Accounts</th><td>{preview.accounts_now.toLocaleString()}</td><td>{preview.accounts.toLocaleString()}</td></tr>
          <tr><th scope="row">Tasks</th><td>{preview.tasks_now.toLocaleString()}</td><td>{preview.tasks.toLocaleString()}</td></tr>
        </tbody>
      </table>
      {#if !preview.yours}
        <p class="warning" role="note"><strong>You can’t look after the server after this.</strong> Your account isn’t an administrator in this backup. {preview.accounts ? 'Someone who is has to sign in.' : 'It has no accounts, so whoever opens the server first becomes administrator.'}</p>
      {/if}
      <ul>
        <li>A new backup of the current state is made first, so you can always go back to this moment.</li>
        <li>Accounts and passwords are those of the backup too, so you may have to sign in again.</li>
        <li>Nobody can save changes until it’s done.</li>
      </ul>
      <label class="stack">{preview.needs_password ? 'Your password, to confirm' : `Type ${email} to confirm`}
        <input class="field" type={preview.needs_password ? 'password' : 'email'} autocomplete={preview.needs_password ? 'current-password' : 'off'} required data-autofocus
          aria-invalid={!!error} aria-describedby={error ? 'restore-error' : undefined} bind:value={confirmation} oninput={() => (error = '')} /></label>
      {#if error}<p id="restore-error" class="error small" role="alert">{error}</p>{/if}
      <div class="row buttons">
        <button class="btn delete" aria-busy={busy} disabled={busy || !ready}>{busy ? 'Restoring…' : 'Back up and restore'}</button>
        <button type="button" class="btn" disabled={busy} onclick={() => onclose(false)}>Cancel</button>
      </div>
    </form>
  </Modal>
{/if}

<style>
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  table { border-collapse: collapse; }
  th, td { padding: 6px 10px 6px 0; border-bottom: 1px solid var(--line-soft); text-align: left; font-variant-numeric: tabular-nums; }
  thead th { color: var(--muted); font-size: 13px; }
  tbody th { font-weight: 500; }
  ul { display: grid; gap: 6px; padding-left: 18px; list-style: disc; }
  .warning { padding: 10px 12px; border: 1px solid var(--soon); border-radius: 10px; background: color-mix(in srgb, var(--soon) 9%, var(--bg-raised)); }
  .error { margin-top: -8px; color: var(--danger); }
  .buttons { flex-wrap: wrap; gap: 8px; }
  .delete { background: var(--danger); color: var(--bg-raised); }
</style>
