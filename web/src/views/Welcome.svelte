<script lang="ts">
  // Everything for visitors: sign in, first setup, invites and password resets.
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { go, route } from '../lib/router.svelte'
  import { store } from '../lib/store.svelte'
  import { start } from '../lib/sync.svelte'

  const auth = $derived(store.auth!)
  const token = $derived(route.path.split('/')[2])
  const isInvite = $derived(route.path.startsWith('/invite/'))
  const isReset = $derived(route.path.startsWith('/reset/'))

  let invite = $state<{ inviter: string; project: string | null; allow_signup: boolean }>()
  let creating = $state(false)
  let email = $state('')
  let name = $state('')
  let password = $state('')
  let error = $state(new URLSearchParams(location.search).get('sso_error') ?? '')
  let busy = $state(false)

  $effect(() => {
    if (!isInvite) return
    api<typeof invite>('GET', `/invites/${token}`)
      .then((result) => {
        invite = result
        creating = result!.allow_signup
      })
      .catch((failure) => untrack(() => (error = failure.message)))
  })

  const canCreate = $derived(auth.open_signup || !!invite?.allow_signup)
  const register = $derived(auth.needs_setup || (creating && canCreate))

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      if (isReset) await api('POST', '/auth/reset', { token, password })
      else if (register) await api('POST', '/auth/register', { email, name, password, invite: invite && token })
      else await api('POST', '/auth/login', { email, password })
      // An existing user still has to accept the invite after signing in.
      if (register || !isInvite) go('/', true)
      await start()
    } catch (failure) {
      error = (failure as Error).message
    }
    busy = false
  }
</script>

<main>
  <img src="/icon.svg" alt="" width="52" height="52" />
  <h1>
    {#if isReset}Choose a new password{:else if auth.needs_setup}Welcome to Wobbo{:else if register}Create your account{:else}Sign in to Wobbo{/if}
  </h1>
  {#if auth.needs_setup && !isReset}
    <p class="muted">Create the first account. It will be the administrator of this server.</p>
  {:else if invite}
    <p class="muted">{invite.inviter} invited you{#if invite.project}{' to '}<strong>{invite.project}</strong>{/if}.</p>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if auth.password_login}
    <form onsubmit={submit}>
      {#if !isReset}
        {#if register}<label class="stack">Name<input class="field" required maxlength="100" autocomplete="name" bind:value={name} /></label>{/if}
        <label class="stack">Email<input class="field" type="email" required autocomplete="username" bind:value={email} /></label>
      {/if}
      <label class="stack">
        {isReset ? 'New password' : 'Password'}
        <input class="field" type="password" required minlength={register || isReset ? 8 : undefined}
          autocomplete={register || isReset ? 'new-password' : 'current-password'} bind:value={password} />
      </label>
      <button class="btn primary" disabled={busy}>{isReset ? 'Save password' : register ? 'Create account' : 'Sign in'}</button>
    </form>
  {/if}
  {#if auth.sso && !isReset}
    {#if auth.password_login}<p class="or muted small">or</p>{/if}
    <a class="btn sso" href="/api/auth/sso?to={encodeURIComponent(isInvite ? route.path : '/')}">Continue with {auth.sso}</a>
  {/if}
  {#if auth.password_login && !auth.needs_setup && canCreate && !isReset}
    <button type="button" class="link small" onclick={() => { creating = !creating; error = '' }}>
      {register ? 'I already have an account' : 'Create an account'}
    </button>
  {/if}
</main>

<style>
  main { max-width: 350px; margin: 0 auto; padding: 12vh 18px 40px; display: grid; gap: 14px; }
  form { display: grid; gap: 13px; }
  .btn { padding: 10px; }
  .sso { border: 1px solid var(--line); }
  .or { text-align: center; }
  .link { justify-self: center; }
  .error { color: var(--danger); font-weight: 600; }
</style>
