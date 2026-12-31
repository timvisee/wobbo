<script lang="ts">
  import { ask } from '../../lib/admin'
  import { store } from '../../lib/store.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import { api } from '../../lib/api'
  import Icon from '../Icon.svelte'

  interface Mail { enabled: boolean; host: string; port: number; security: 'tls' | 'starttls' | 'none'; from: string }
  let mail = $state.raw<Mail>()
  let busy = $state(false)
  let error = $state('')
  void ask<Mail>('GET', '/admin/mail').then((result) => (mail = result))

  async function test() {
    busy = true
    error = ''
    try {
      await api('POST', '/admin/mail/test')
      toast(`Sent a test to ${store.user?.email}`)
    } catch (failure) {
      error = (failure as Error).message
    }
    busy = false
  }
</script>

{#if mail}
  <section>
    <h2><Icon name="mail" />Email</h2>
    {#if mail.enabled}
      <div class="row">
        <p class="grow">Sent through {mail.host}, port {mail.port}{mail.security === 'none' ? ', without encryption' : ''}<br /><span class="muted small">From {mail.from}</span></p>
        <button type="button" class="btn" aria-busy={busy} disabled={busy} onclick={test}>{busy ? 'Sending…' : 'Send a test'}</button>
      </div>
      {#if error}<p class="error small" role="alert">That didn’t work. {error}</p>{/if}
    {:else}<p class="muted small">Not set up. With a mail server in the configuration, people can get a link when they forget their password, and invites can be mailed.</p>{/if}
  </section>
{/if}

<style>
  section { max-width: 720px; margin-bottom: 36px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  .row { gap: 14px; padding: 8px 0; }
  p { overflow-wrap: anywhere; }
  .btn { flex: none; }
  .error { color: var(--danger); }
</style>
