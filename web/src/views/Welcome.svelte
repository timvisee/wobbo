<script lang="ts">
  // Everything for visitors: sign in, first setup, invites and password resets.
  import { untrack } from 'svelte'
  import { api, isUnreachable } from '../lib/api'
  import { go, route } from '../lib/router.svelte'
  import { serverName, store } from '../lib/store.svelte'
  import { format } from '../lib/dates'
  import type { AuthInfo } from '../lib/types'
  import { start } from '../lib/sync.svelte'
  import Linkify from '../ui/Linkify.svelte'
  import Loading from '../ui/Loading.svelte'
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

  // Not loaded for someone who is signed in, and opens a link to reset the password.
  const auth = $derived<AuthInfo>(store.auth ?? { needs_setup: false, open_signup: false, password_login: true, forgot_password: false, sso: null, sso_button: null, sso_auto: false, sso_logout: null, name: 'Wobbo', text: '', theme: 'system', accent: 'green', maintenance: null })
  const token = $derived(route.path.split('/')[2])
  const isInvite = $derived(route.path.startsWith('/invite/'))
  const isReset = $derived(route.path.startsWith('/reset/'))

  let invite = $state<{ inviter: string; project: string | null; allow_signup: boolean }>()
  let unreachable = $state(false)
  /** Until we know what the invite is for. */
  let opening = $state(untrack(() => isInvite))
  let creating = $state(false)
  let forgot = $state(false)
  /** Who a link was sent to, if they have an account. */
  let sentTo = $state('')
  let email = $state('')
  let name = $state('')
  let password = $state('')
  let newPassword = $state<NewPassword>()
  let form = $state<HTMLFormElement>()
  let error = $state(new URLSearchParams(location.search).get('sso_error') ?? '')
  let busy = $state(false)

  $effect(() => {
    if (!isInvite) return
    api<typeof invite>('GET', `/invites/${token}`)
      .then((result) => {
        invite = result
        creating = result!.allow_signup
      })
      .catch((failure) => untrack(() => {
        error = failure.message
        unreachable = isUnreachable(failure)
      }))
      .finally(() => (opening = false))
  })

  // People who are signed in already get back in by themselves.
  $effect(() => {
    if (!auth.maintenance) return
    const timer = setInterval(() => api<AuthInfo>('GET', '/auth').then((next) => (next.maintenance ? undefined : start())).catch(() => {}), 10_000)
    return () => clearInterval(timer)
  })

  const hasBadInvite = $derived(isInvite && !invite && !opening)
  const canCreate = $derived(auth.open_signup || !!invite?.allow_signup)
  const register = $derived(auth.needs_setup || (creating && canCreate))

  const asking = $derived(forgot && auth.forgot_password && !register && !isReset)
  async function askForLink() {
    busy = true
    error = ''
    try {
      await api('POST', '/auth/forgot', { email })
      sentTo = email
    } catch (failure) {
      error = (failure as Error).message
    }
    busy = false
  }
  // Type right away, except where that makes a keyboard cover half of the page.
  $effect(() => {
    void [register, asking]
    if (matchMedia('(pointer: fine)').matches) form?.querySelector('input')?.focus()
  })

  const ssoLink = (to: string) => `/api/auth/sso?to=${encodeURIComponent(to)}`
  // Not after signing out, as that would sign in again.
  const signedOut = sessionStorage.getItem('signed-out')
  const leaving = untrack(() => {
    if (signedOut === 'sso' && auth.sso_logout) {
      sessionStorage.setItem('signed-out', 'yes')
      return auth.sso_logout
    }
    if (auth.sso_auto && !signedOut && !error && !isInvite && !isReset) return ssoLink(location.pathname + location.search)
  })
  if (leaving) location.replace(leaving)

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (newPassword && !newPassword.check()) return
    if (asking) return askForLink()
    busy = true
    error = ''
    try {
      type Joined = { project_id: string | null }
      let joined: Joined | undefined
      if (isReset) await api('POST', '/auth/reset', { token, password })
      else if (register) joined = await api<Joined>('POST', '/auth/register', { email, name, password, invite: invite && token })
      else {
        await api('POST', '/auth/login', { email, password })
        // If this doesn't work, the page of the invite tells why.
        if (isInvite) joined = await api<Joined>('POST', `/invites/${token}/accept`).catch(() => undefined)
      }
      if (joined?.project_id) go(`/project/${joined.project_id}`, true)
      else if (register || !isInvite) go('/', true)
      await start()
    } catch (failure) {
      error = (failure as Error).message
      // Most likely that is what was wrong.
      const field = form?.querySelector<HTMLInputElement>('[type=password]')
      field?.focus()
      field?.select()
    }
    busy = false
  }
</script>

<div class="welcome" style:color={inkOf(light)} style:background={groundOf(light)}>
  <div class="view">
    <Landscape {hour} />
    <div class="greeting">
      <p class="hello">{greeting}</p>
      <p>{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</p>
    </div>
  </div>
  <main>
    <img src="/icon.svg" alt="" width="48" height="48" />
    <h1>
      {#if isReset}Choose a new password{:else if asking}Forgot your password?{:else if auth.needs_setup}Welcome to {serverName()}{:else if register}Create your account{:else if opening}Opening your invite{:else}Sign in to {serverName()}{/if}
    </h1>
    {#if auth.needs_setup && !isReset}
      <p class="muted">Create the first account. It will be the administrator of this server.</p>
    {:else if invite}
      <p class="muted">{invite.inviter} invited you{#if invite.project}{' to '}<strong>{invite.project}</strong>{/if}.</p>
    {/if}
    {#if auth.text && !auth.needs_setup && !isReset}<p class="text"><Linkify text={auth.text} /></p>{/if}
    {#if auth.maintenance}<p class="closed"><strong>Closed for maintenance.</strong> {auth.maintenance} Only administrators can sign in until then.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if hasBadInvite && !unreachable}<p class="muted">Ask whoever sent it for a new one. Have an account already? Then sign in here.</p>{/if}

    {#if leaving}
      <p class="muted">One moment…</p>
    {:else if opening}
      <Loading small />
    {:else if asking && sentTo}
      <p role="status">If there is an account for <strong>{sentTo}</strong>, a link to choose a new password is on its way. It works for an hour.</p>
    {:else if auth.password_login}
      {#if asking}<p class="muted">Get a link by email to choose a new one.</p>{/if}
      <form onsubmit={submit} bind:this={form}>
        {#if !isReset}
          {#if register}<label class="stack">Name<input class="field" required maxlength="100" autocomplete="name" bind:value={name} /></label>{/if}
          <label class="stack">Email<input class="field" type="email" required autocomplete="username" bind:value={email} /></label>
        {/if}
        {#if register || isReset}
          <NewPassword label={isReset ? 'New password' : 'Password'} personal={[name, email]} bind:value={password} bind:this={newPassword} />
        {:else if !asking}
          <label class="stack">Password<input class="field" type="password" required autocomplete="current-password" bind:value={password} /></label>
        {/if}
        <button class="btn primary" disabled={busy}>{isReset ? 'Save password' : register ? 'Create account' : asking ? 'Send link' : 'Sign in'}</button>
      </form>
    {/if}
    {#if auth.sso && !isReset && !leaving && !asking}
      {#if auth.password_login}<p class="or muted small">or</p>{/if}
      <a class={['btn sso', { primary: !auth.password_login }]} href={ssoLink(isInvite ? route.path : '/')}>{auth.sso_button}</a>
    {/if}
    {#if auth.forgot_password && !register && !isReset && !leaving}
      <button type="button" class="link small" onclick={() => { forgot = !forgot; sentTo = ''; error = '' }}>{asking ? 'Back to signing in' : 'Forgot your password?'}</button>
    {/if}
    {#if auth.password_login && !auth.needs_setup && canCreate && !isReset && !asking}
      <button type="button" class="link small" onclick={() => { creating = !creating; error = '' }}>
        {register ? 'I already have an account' : 'Create an account'}
      </button>
    {/if}
  </main>
</div>

<style>
  /* Keeps the form close to the view on very wide screens. */
  .welcome { --side: clamp(24px, 7vw, 110px); position: relative; display: grid; grid-template-columns: 1fr minmax(360px, 420px); align-items: center; gap: 48px; min-height: 100dvh; padding: 40px max(var(--side), (100vw - 1480px) / 2) 40px var(--side); overflow: hidden; }
  .view { align-self: start; }
  .greeting { position: relative; padding-top: 6vh; font-size: 18px; }
  .hello { margin-bottom: 10px; font-size: clamp(38px, min(5.4vw, 9.5vh), 76px); font-weight: 700; line-height: 1.08; letter-spacing: -0.035em; }
  main { position: relative; display: grid; gap: 20px; padding: 40px 38px 38px; border-radius: 24px; background: var(--bg); color: var(--text); box-shadow: 0 24px 70px rgb(10 16 34 / 0.3); animation: arrive 0.5s ease-out; }
  @keyframes arrive { from { opacity: 0; transform: translateY(16px); } }
  h1 { margin-top: 2px; }
  form { display: grid; gap: 18px; }
  form label { gap: 6px; }
  .btn { padding: 11px; }
  form .btn { margin-top: 6px; }
  .sso:not(.primary) { border: 1px solid var(--line); }
  .closed { padding: 12px 14px; border-radius: 10px; background: color-mix(in srgb, var(--soon) 14%, var(--bg)); font-size: 14px; white-space: pre-wrap; }
  .text { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.5; }
  .or { text-align: center; }
  .link { justify-self: center; }
  @media (max-width: 860px) {
    /* The form at the bottom, near the thumbs, and the view in what is left. */
    .welcome { grid-template: minmax(270px, 1fr) auto / 1fr; gap: 0; padding: 0; }
    .view { position: relative; align-self: stretch; }
    .greeting { padding: 36px 24px 0; font-size: 16px; }
    .hello { margin-bottom: 6px; }
    main { width: 100%; max-width: 480px; justify-self: center; gap: 18px; padding: 30px 24px calc(32px + env(safe-area-inset-bottom)); margin-top: -22px; border-radius: 24px 24px 0 0; }
  }
  @media (min-width: 540px) and (max-width: 860px) {
    .greeting { padding: 56px 48px 0; }
    main { padding: 40px 38px 38px; margin-bottom: 56px; border-radius: 24px; }
  }
  .error { color: var(--danger); font-weight: 600; }
</style>
