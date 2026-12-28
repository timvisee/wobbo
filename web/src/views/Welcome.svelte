<script lang="ts">
  // Everything for visitors: sign in, first setup, invites and password resets.
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { go, route } from '../lib/router.svelte'
  import { store } from '../lib/store.svelte'
  import { format } from '../lib/dates'
  import { start } from '../lib/sync.svelte'
  import NewPassword from '../ui/NewPassword.svelte'
  import Landscape, { groundOf, inkOf, lightAt } from '../ui/Landscape.svelte'

  // Moves along with the day, also while the page stays open.
  const hourNow = () => new Date().getHours() + new Date().getMinutes() / 60
  let hour = $state(hourNow())
  $effect(() => {
    const timer = setInterval(() => (hour = hourNow()), 60_000)
    return () => clearInterval(timer)
  })
  const light = $derived(lightAt(hour))
  const greeting = $derived(hour < 5 ? 'Still up?' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening')

  const auth = $derived(store.auth!)
  const token = $derived(route.path.split('/')[2])
  const isInvite = $derived(route.path.startsWith('/invite/'))
  const isReset = $derived(route.path.startsWith('/reset/'))

  let invite = $state<{ inviter: string; project: string | null; allow_signup: boolean }>()
  let creating = $state(false)
  let email = $state('')
  let name = $state('')
  let password = $state('')
  let newPassword = $state<NewPassword>()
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
    if (newPassword && !newPassword.check()) return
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

<div class="welcome" style:color={inkOf(light)} style:background={groundOf(light)}>
  <Landscape {hour} />
  <div class="greeting">
    <p class="hello">{greeting}</p>
    <p>{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</p>
  </div>
  <main>
    <img src="/icon.svg" alt="" width="44" height="44" />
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
        {#if register || isReset}
          <NewPassword label={isReset ? 'New password' : 'Password'} personal={[name, email]} bind:value={password} bind:this={newPassword} />
        {:else}
          <label class="stack">Password<input class="field" type="password" required autocomplete="current-password" bind:value={password} /></label>
        {/if}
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
</div>

<style>
  .welcome { position: relative; display: grid; grid-template-columns: 1fr minmax(360px, 420px); align-items: center; gap: 40px; min-height: 100dvh; padding: 32px clamp(20px, 7vw, 110px); overflow: hidden; }
  .greeting { position: relative; align-self: start; padding-top: 7vh; font-size: 18px; }
  .hello { font-size: clamp(40px, 5.4vw, 76px); font-weight: 700; line-height: 1.08; letter-spacing: -0.035em; }
  main { position: relative; display: grid; gap: 14px; padding: 34px 32px 30px; border-radius: 22px; background: var(--bg); color: var(--text); box-shadow: 0 24px 70px rgb(10 16 34 / 0.3); animation: arrive 0.5s ease-out; }
  @keyframes arrive { from { opacity: 0; transform: translateY(16px); } }
  form { display: grid; gap: 13px; }
  .btn { padding: 10px; }
  .sso { border: 1px solid var(--line); }
  .or { text-align: center; }
  .link { justify-self: center; }
  @media (max-width: 860px) {
    /* The form at the bottom, near the thumbs, below a strip of the view. */
    .welcome { grid-template: minmax(200px, 1fr) auto / 1fr; gap: 0; padding: 0; }
    .greeting { padding: 34px 22px 0; font-size: 16px; }
    main { width: 100%; max-width: 480px; justify-self: center; padding: 26px 22px calc(28px + env(safe-area-inset-bottom)); border-radius: 22px 22px 0 0; }
  }
  .error { color: var(--danger); font-weight: 600; }
</style>
