<script lang="ts">
  // Deleting your own account, after telling what happens.
  import { api } from '../lib/api'
  import { deleteDemo } from '../lib/demo-account.svelte'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  interface Preview {
    last_admin: boolean
    needs_password: boolean
    /** What is only theirs, without the inbox. */
    projects: number
    open_tasks: number
    passed_on: { name: string; to: string }[]
  }

  let preview = $state.raw<Preview>()
  let loading = $state(false)
  let busy = $state(false)
  let confirmation = $state('')
  let error = $state('')
  const email = $derived(store.user?.email ?? '')
  const ready = $derived(preview?.needs_password ? !!confirmation : confirmation.trim().toLowerCase() === email)

  async function open() {
    if (store.user!.demo_until) return void deleteDemo()
    confirmation = error = ''
    loading = true
    preview = await api<Preview>('GET', '/me/delete').catch((failure) => { showError(failure); return undefined })
    loading = false
  }
  async function remove(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    // This also ends up on the page to sign in.
    const done = await request('POST', '/me/delete', preview!.needs_password ? { password: confirmation } : { email: confirmation }, (failure) => (error = failure.message))
    busy = false
    if (done) toast('Your account is deleted')
  }
  const count = (amount: number, word: string) => `${amount.toLocaleString()} ${word}${amount === 1 ? '' : 's'}`
</script>

<section>
  <h2><Icon name="trash" />Delete account</h2>
  <div class="row">
    <p class="muted grow">{store.user?.demo_until ? 'For good, with everything in it. This happens by itself when the time is up.' : 'For good, with everything that only you use. You see what happens to shared projects first.'}</p>
    <button type="button" class="btn danger" aria-busy={loading} disabled={loading} onclick={open}>Delete my account…</button>
  </div>
</section>

{#if preview}
  <Modal title="Delete your account?" onclose={() => (preview = undefined)}>
    {#if preview.last_admin}
      <div class="body">
        <p>You are the only administrator, so nobody could look after this server anymore. Make someone else administrator first.</p>
        <div class="row buttons"><a class="btn primary" href="/admin/people">Go to people</a><button type="button" class="btn" onclick={() => (preview = undefined)}>Close</button></div>
      </div>
    {:else}
      <form class="body" onsubmit={remove}>
        <ul>
          <li>Your inbox{preview.projects ? ` and ${count(preview.projects, 'project')} that only you use` : ''} will be gone, with {count(preview.open_tasks, 'open task')} and everything you completed there.</li>
          {#if preview.passed_on.length}
            <li>Projects that you share go to someone else in them:
              <ul class="passed">{#each preview.passed_on as { name, to }, index (index)}<li><strong>{name}</strong> to {to}</li>{/each}</ul></li>
          {/if}
          <li>Links, displays, API keys and webhooks that you made stop working.</li>
        </ul>
        <p>This can’t be undone. To keep a copy, <a href="/settings/data">download an export</a> first.</p>
        <label class="stack">{preview.needs_password ? 'Your password, to confirm' : `Type ${email} to confirm`}
          <input class="field" type={preview.needs_password ? 'password' : 'email'} autocomplete={preview.needs_password ? 'current-password' : 'off'} required
            aria-invalid={!!error} aria-describedby={error ? 'delete-error' : undefined} bind:value={confirmation} oninput={() => (error = '')} /></label>
        {#if error}<p id="delete-error" class="error small" role="alert">{error}</p>{/if}
        <div class="row buttons">
          <button class="btn delete" aria-busy={busy} disabled={busy || !ready}>{busy ? 'Deleting…' : 'Delete my account'}</button>
          <button type="button" class="btn" onclick={() => (preview = undefined)}>Cancel</button>
        </div>
      </form>
    {/if}
  </Modal>
{/if}

<style>
  section { margin-top: 44px; padding: 16px 18px; border: 1px solid color-mix(in srgb, var(--danger) 45%, var(--line)); border-radius: 12px; }
  section h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  section h2 :global(svg) { color: var(--danger); }
  section .row { flex-wrap: wrap; gap: 12px 20px; }
  section .grow { flex-basis: 260px; }
  .body { display: grid; gap: 14px; padding: 8px 18px 18px; }
  .body > ul { display: grid; gap: 8px; padding-left: 18px; list-style: disc; }
  .passed { max-height: 180px; margin-top: 4px; overflow: auto; }
  li { overflow-wrap: anywhere; }
  .error { margin-top: -8px; color: var(--danger); }
  .delete { background: var(--danger); color: var(--bg-raised); }
</style>
