<script lang="ts">
  // Gives the app on this device access to the account, see src/app_sign_in.rs.
  import { api } from '../lib/api'
  import { APP } from '../lib/app-link'
  import { keep } from '../lib/keep'
  import { request } from '../lib/sync.svelte'
  import { foundApp } from '../lib/app-link.svelte'
  import { serverName, store } from '../lib/store.svelte'
  import Empty from '../ui/Empty.svelte'

  const query = new URLSearchParams(location.search)
  const challenge = query.get('challenge') ?? ''
  const given = query.get('state') ?? ''
  const device = query.get('device')?.trim().slice(0, 60)

  /** Who signs in again in the app, which can be someone else than here. */
  const again = query.get('email')?.trim().toLowerCase().slice(0, 200)
  const isOther = $derived(!!again && !!store.user && again !== store.user.email.toLowerCase())

  let busy = $state(false)
  let error = $state('')
  /** For browsers that only open an app from a click. */
  let link = $state('')

  /** Signing in again comes back to this page. */
  function other() {
    keep('signed-out', store.user?.has_sso ? 'sso' : 'yes', sessionStorage)
    void request('POST', '/auth/logout')
  }

  async function allow() {
    busy = true
    error = ''
    try {
      const { code } = await api<{ code: string }>('POST', '/auth/app', { challenge })
      link = `${APP}/signed-in?${new URLSearchParams({ code, state: given })}`
      foundApp()
      location.href = link
    } catch (failure) {
      error = (failure as Error).message
    }
    busy = false
  }
</script>

<div class="page">
  <header><h1>Sign in to the app</h1></header>
  {#if !challenge || !given}
    <Empty mood="puzzled" title="This link isn’t complete" text="Start signing in from the Wobbo app on your phone." />
    <a class="btn" href="/">Go to your tasks</a>
  {:else if link}
    <Empty mood="happy" title="You can go back to the app" text="It opens by itself in most browsers. The button works for a few minutes, once." />
    <a class="btn primary" href={link}>Open the app</a>
  {:else if isOther}
    <Empty mood="puzzled" title="You’re signed in as {store.user?.name} here" text="The app asks for {again}. Sign in with that account to go on where you left off." />
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button type="button" class="btn primary" onclick={other}>Sign in as {again}</button>
    <p class="muted small">Or <button type="button" class="link" disabled={busy} onclick={allow}>use the app as {store.user?.name}</button></p>
  {:else}
    <Empty mood="hello" title="Use Wobbo{device ? ` on ${device}` : ' for Android'} as {store.user?.name}?" text="The app gets access to your account on {serverName()}. Only continue if you just started signing in from the app yourself." />
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button type="button" class="btn primary" disabled={busy} onclick={allow}>Continue to the app</button>
    <p class="muted small">Signed in as {store.user?.email}. <button type="button" class="link" onclick={other}>Use another account</button></p>
  {/if}
</div>

<style>
  .btn { display: block; width: fit-content; max-width: 100%; overflow-wrap: anywhere; margin: -44px auto 0; }
  p { margin-top: 18px; text-align: center; }
  .error { margin: -52px 0 62px; color: var(--danger); }
</style>
