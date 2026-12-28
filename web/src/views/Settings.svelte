<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import type { AuthInfo } from '../lib/types'

  const user = $derived(store.user!)
  let name = $state(untrack(() => store.user!.name))
  let current = $state('')
  let password = $state('')
  let auth = $state<AuthInfo>()
  api<AuthInfo>('GET', '/auth').then((result) => (auth = result)).catch(showError)

  async function saveName(event: SubmitEvent) {
    event.preventDefault()
    if (await request('PATCH', '/me', { name })) toast('Name saved')
  }
  async function savePassword(event: SubmitEvent) {
    event.preventDefault()
    if (await request('POST', '/me/password', { current, password })) {
      current = password = ''
      toast('Password saved, other devices are signed out')
    }
  }
</script>

<div class="page">
  <header><h1>Settings</h1></header>
  <form onsubmit={saveName}>
    <h2>Profile</h2>
    <label class="stack">Name<input class="field" required maxlength="100" bind:value={name} /></label>
    <p class="muted small">Your email address is {user.email}</p>
    <button class="btn primary">Save name</button>
  </form>
  {#if auth?.password_login}
    <form onsubmit={savePassword}>
      <h2>{user.has_password ? 'Change password' : 'Set a password'}</h2>
      <input type="text" hidden autocomplete="username" value={user.email} />
      {#if user.has_password}
        <label class="stack">Current password<input class="field" type="password" required autocomplete="current-password" bind:value={current} /></label>
      {/if}
      <label class="stack">New password<input class="field" type="password" required minlength="8" autocomplete="new-password" bind:value={password} /></label>
      <button class="btn primary">Save password</button>
    </form>
  {/if}
  {#if auth?.sso}
    <section>
      <h2>Single sign-on</h2>
      {#if user.has_sso}
        <p>Your account is connected to {auth.sso}.</p>
      {:else}
        <p>Connect your account to sign in with {auth.sso}.</p>
        <a class="btn" href="/api/auth/sso?link=true&to=/settings">Connect {auth.sso}</a>
      {/if}
    </section>
  {/if}
</div>

<style>
  form, section { display: grid; gap: 12px; justify-items: start; max-width: 400px; margin-bottom: 36px; }
  label { width: 100%; }
  h2 { font-size: 17px; }
</style>
