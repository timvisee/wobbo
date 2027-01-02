<script lang="ts">
  // Everything for visitors: sign in, first setup, invites and password resets.
  import { keep } from '../lib/keep'
  import { takeSsoError } from '../lib/sso'
  import { untrack } from 'svelte'
  import { ApiError, api, isUnreachable } from '../lib/api'
  import { go, route } from '../lib/router.svelte'
  import { serverName, store } from '../lib/store.svelte'
  import { format } from '../lib/dates'
  import type { AuthInfo } from '../lib/types'
  import { countChanges } from '../lib/local'
  import { start } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import DemoWelcome from '../ui/DemoWelcome.svelte'
  import Icon from '../ui/Icon.svelte'
  import Linkify from '../ui/Linkify.svelte'
  import Loading from '../ui/Loading.svelte'
  import Mascot from '../ui/Mascot.svelte'
  import { backText } from '../lib/back'
  import NewPassword from '../ui/NewPassword.svelte'
  import LockOut from '../ui/LockOut.svelte'
  import Landscape, { groundOf, inkOf, lightAt } from '../ui/Landscape.svelte'
  import Weather from '../ui/Weather.svelte'
  import { isNewYear, seasonAt } from '../lib/season'

  // Moves along with the day, also while the page stays open.
  const hourNow = () => new Date().getHours() + new Date().getMinutes() / 60
  let hour = $state(hourNow())
  $effect(() => {
    const timer = setInterval(() => (hour = hourNow()), 60_000)
    return () => clearInterval(timer)
  })
  const light = $derived(lightAt(hour))
  // Looked up again with the hour, for a page that stays open.
  const season = $derived((void hour, seasonAt(new Date())))
  const fireworks = $derived((void hour, isNewYear(new Date())) && (light === 'dusk' || light === 'night'))
  const greeting = $derived(hour < 5 ? 'Still up?' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening')

  // Not there yet for someone who is signed in, and opens a link to reset the password.
  let loaded = $state<AuthInfo>()
  const auth = $derived<AuthInfo>(store.auth ?? loaded ?? { needs_setup: false, open_signup: false, verify_email: false, password_login: true, forgot_password: false, sso: null, sso_button: null, sso_auto: false, sso_logout: null, name: 'Wobbo', text: '', theme: 'system', accent: 'green', maintenance: null })
  const token = $derived(route.path.split('/')[2])
  const isInvite = $derived(route.path.startsWith('/invite/'))
  const isReset = $derived(route.path.startsWith('/reset/'))
  /** A link that shows that an email address is someone's. */
  const isConfirm = $derived(route.path.startsWith('/confirm/'))

  let invite = $state<{ inviter: string; project: string | null; allow_signup: boolean }>()
  /** Who a link to choose a new password is for. */
  let resetting = $state<{ name: string; email: string; two_step: boolean }>()
  /** Until we know what the link is for. */
  let revokeKeys = $state(false)
  let confirming = $state<{ name: string; email: string; new: boolean }>()
  let opening = $state(untrack(() => isInvite || isReset || isConfirm))
  /** The link doesn't work anymore. Other trouble goes away by trying again. */
  let expired = $state(false)
  let retry = $state(false)
  let creating = $state(false)
  let forgot = $state(false)
  /** Who a link was sent to, if they have an account. */
  let sentTo = $state('')
  // The app knows who signs in again.
  const given = (route.path === '/connect-app' && new URLSearchParams(location.search).get('email')) || ''
  let email = $state(given)
  let name = $state('')
  let password = $state('')
  /** The password is right, and now a code is needed too. */
  let askingCode = $state(false)
  let backup = $state(false)
  let code = $state('')
  let newPassword = $state<NewPassword>()
  let form = $state<HTMLFormElement>()
  let error = $state(takeSsoError())
  let busy = $state(false)

  async function openLink() {
    opening = true
    expired = retry = false
    error = ''
    try {
      if (!store.auth) loaded = await api<AuthInfo>('GET', '/auth')
      if (isReset) resetting = await api<typeof resetting>('GET', `/auth/reset/${token}`)
      else if (isConfirm) confirming = await api<typeof confirming>('GET', `/auth/confirm/${token}`)
      else {
        invite = await api<typeof invite>('GET', `/invites/${token}`)
        creating = invite!.allow_signup
      }
    } catch (failure) {
      expired = failure instanceof ApiError && [400, 404].includes(failure.status)
      retry = !expired
      if (!expired || isInvite) error = (failure as Error).message
    }
    opening = false
  }
  // Only whether it is, as the rest of it is loaded by opening the link.
  const closed = $derived(!!auth.maintenance)
  // Again once maintenance is over.
  $effect(() => {
    if (!isInvite && !isReset && !isConfirm) return
    if (closed) opening = false
    else untrack(openLink)
  })

  // People who are signed in already get back in by themselves.
  $effect(() => {
    if (!auth.maintenance) return
    const timer = setInterval(() => api<AuthInfo>('GET', '/auth').then((next) => (next.maintenance ? undefined : start())).catch(() => {}), 10_000)
    return () => clearInterval(timer)
  })

  /** Changes on this device that were not sent before the session ended. */
  let waiting = $state(0)
  countChanges().then((count) => (waiting = count))

  const canCreate = $derived(auth.open_signup || !!invite?.allow_signup)
  /** Not for who follows a link, or is already busy with something else. */
  const isPlain = $derived(!isInvite && !isReset && !isConfirm && !auth.needs_setup && !auth.maintenance)
  const demo = $derived(isPlain && !creating && !forgot && !askingCode ? auth.demo : undefined)
  /** The rest is only for who knows about it, such as an administrator. */
  const onlyDemo = $derived(!!demo && !!auth.hide_sign_in && !new URLSearchParams(location.search).has('sign-in'))
  const register = $derived(auth.needs_setup || (creating && canCreate))
  /** They choose a password after opening a link in an email. */
  const mailsLink = $derived(register && !auth.needs_setup && auth.verify_email)

  const asking = $derived((isReset ? expired : forgot) && !register)
  /** A link to choose a new password that works. */
  const choosing = $derived(isReset && !!resetting && !expired)
  const hasForm = $derived(auth.password_login && !onlyDemo && !(asking && !auth.forgot_password) && (!isReset || choosing || asking) && !(isInvite && retry) && (!isConfirm || (!!confirming && !expired)))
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
    void [register, asking, choosing, askingCode, backup]
    if (demo) return
    if (matchMedia('(pointer: fine)').matches) (form?.querySelector<HTMLInputElement>(given && !register && !asking ? '[type=password]' : 'input:not([readonly])') ?? form?.querySelector('input'))?.focus()
  })

  /** Signing in to the app, which happens here. */
  const isApp = $derived(route.path === '/connect-app')
  const ssoLink = (to: string) => `/api/auth/sso?to=${encodeURIComponent(to)}`
  // Not after signing out, as that would sign in again.
  const signedOut = sessionStorage.getItem('signed-out')
  const leaving = untrack(() => {
    if (signedOut === 'sso' && auth.sso_logout) {
      keep('signed-out', 'yes', sessionStorage)
      return auth.sso_logout
    }
    if (auth.sso_auto && !auth.demo && !signedOut && !error && !location.search.includes('sso_error') && !isInvite && !isReset && !isConfirm) return ssoLink(location.pathname + location.search)
  })
  if (leaving) location.replace(leaving)

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (newPassword && !newPassword.check()) return
    if (asking) return askForLink()
    busy = true
    error = ''
    try {
      type Joined = { project_id: string | null; setup?: boolean; confirm?: true; email?: string }
      let joined: Joined | undefined
      if (isConfirm) {
        joined = await api<Joined>('POST', '/auth/confirm', { token, password })
        if (joined.email) toast(`Your email address is ${joined.email} now`)
      } else if (choosing) {
        await api('POST', '/auth/reset', { token, password, code, revoke_keys: revokeKeys })
        toast('Your new password is saved')
      }
      else if (register) joined = await api<Joined>('POST', '/auth/register', { email, name, password, invite: invite && token })
      else {
        const answer = await api<{ code_required?: true; codes_left?: number } | undefined>('POST', '/auth/login', { email, password, code: askingCode ? code : undefined })
        if (answer?.code_required) {
          askingCode = true
          busy = false
          return
        }
        if (answer?.codes_left !== undefined) toast(answer.codes_left ? `You have ${answer.codes_left} backup ${answer.codes_left === 1 ? 'code' : 'codes'} left` : 'That was your last backup code. Create new ones in your settings')
        // If this doesn't work, the page of the invite tells why.
        if (isInvite) joined = await api<Joined>('POST', `/invites/${token}/accept`).catch(() => undefined)
      }
      if (joined?.confirm) {
        sentTo = email
        busy = false
        return
      }
      if (isApp) {
        // Continues there, whatever the way to sign in was.
      } else if (joined?.project_id) go(`/project/${joined.project_id}`, true)
      else if (joined?.setup) go('/setup', true)
      // Otherwise they continue at what they opened, such as a link to a task.
      else if (joined?.email && store.user) {
        // The form there starts with the address as it is now.
        await start()
        go('/settings/account', true)
      } else if (register || choosing || isConfirm || (signedOut && !isInvite && !isApp)) go('/', true)
      await start()
      // A new address can be confirmed without being signed in.
      if (!store.user && !joined?.email) {
        const { protocol, host } = location
        error = `Your browser didn’t keep you signed in.${protocol === 'http:' ? ` Open this server at its address that starts with https://, instead of http://${host}.` : ' Allow cookies for this page, and try again.'}`
      }
    } catch (failure) {
      error = (failure as Error).message
      if (isUnreachable(failure)) error += '. Check your connection, and try again.'
      // Most likely that is what was wrong.
      const field = form?.querySelector<HTMLInputElement>(askingCode ? '[name=code]' : (failure as ApiError).status === 409 ? '[type=email]:not([readonly])' : '[type=password]')
      field?.focus()
      field?.select()
    }
    busy = false
  }
</script>

<div class="welcome" style:color={inkOf(light)} style:background={groundOf(light, season)}>
  <div class="view">
    <Landscape {hour} {season} />
    <Weather {season} {fireworks} />
    {#if auth.back_url}<a class="back" href={auth.back_url}><Icon name="left" size={18} /><span>{backText({ back_url: auth.back_url, back_text: auth.back_text })}</span></a>{/if}
    <div class="greeting">
      <p class="hello">{greeting}</p>
      <p>{format(store.today, { weekday: 'long', day: 'numeric', month: 'long' })}</p>
    </div>
  </div>
  <main>
    <Mascot mood={auth.maintenance ? 'working' : (isReset || isInvite || isConfirm) && expired ? 'puzzled' : 'hello'} size={84} />
    <h1>
      {#if opening}Opening your {isInvite ? 'invite' : 'link'}{:else if (isReset || isConfirm) && expired}This link no longer works{:else if isReset}Choose a new password{:else if isConfirm}{confirming?.new ? 'Choose a password' : 'Confirm your email address'}{:else if sentTo && mailsLink}Check your email{:else if asking}Forgot your password?{:else if auth.needs_setup}Set up {serverName()}{:else if register}Create your account{:else if askingCode}Enter your code{:else if demo}Try {serverName()}{:else}Sign in to {serverName()}{/if}
    </h1>
    {#if auth.needs_setup && !isReset}
      <p class="muted">This server is new, and has no accounts yet.</p>
      <div class="first" role="note">
        <Icon name="lock" size={20} />
        <p><strong>{auth.password_login ? 'You’re creating the administrator account.' : 'Whoever signs in first becomes the administrator.'}</strong> With it you manage this server and invite others. After this, we’ll go through a few settings.</p>
      </div>
    {:else if invite}
      <p class="muted">{invite.inviter} invited you to <strong>{invite.project ?? serverName()}</strong>. {#if register}It’s a todo app, for your own lists and those you share.{/if}</p>
      {#if !canCreate}<p class="muted">You need an account to join. Don’t have one yet? Ask {invite.inviter} how to get one.</p>{/if}
    {:else if choosing}
      <p class="muted">For your account <strong>{resetting!.email}</strong>.</p>
    {:else if isReset && expired}
      <p class="muted">A link to choose a password works once, and not for long. {#if !auth.forgot_password}Ask for a new one from whoever sent it.{:else if !sentTo}Get a new one by email.{/if}</p>
    {/if}
    {#if isConfirm && expired}<p class="muted">It works once, for a day. Create your account again to get a new one, or sign in if you have one already.</p>
    {:else if confirming?.new}<p class="muted">Hi {confirming.name}! With this you sign in as <strong>{confirming.email}</strong>.</p>
    {:else if confirming}<p class="muted">Use <strong>{confirming.email}</strong> for the account of {confirming.name}?</p>{/if}
    {#if auth.text && !auth.needs_setup && !isReset && !isConfirm}<p class="text"><Linkify text={auth.text} /></p>{/if}
    {#if auth.maintenance}<p class="closed"><strong>Closed for maintenance.</strong> {auth.maintenance} Only administrators can sign in until then.</p>{/if}
    {#if waiting && !register && !isReset}<p class="muted">{waiting === 1 ? '1 change is' : `${waiting} changes are`} saved on this device, and will sync after signing in again.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if retry}<button type="button" class="btn primary" onclick={openLink}>Try again</button>{/if}
    {#if isInvite && expired}<p class="muted">Used it before? Then you have an account, and can sign in here. Otherwise, ask whoever sent it for a new one.</p>{/if}

    {#if demo}
      <DemoWelcome {demo} ondone={() => { if (signedOut && !isApp) go('/', true) }} />
      {#if hasForm || (auth.sso && !onlyDemo)}<p class="or muted small">or sign in</p>{/if}
    {/if}
    {#if leaving}
      <Loading small text="One moment…" />
    {:else if opening}
      <Loading small />
    {:else if mailsLink && sentTo}
      <p role="status">Open the link that we sent to <strong>{sentTo}</strong> to choose a password. It works for a day.</p>
      <p class="muted small">Nothing there? Look in the spam folder too. <button type="button" class="link" onclick={() => (sentTo = '')}>Try again</button></p>
    {:else if asking && sentTo}
      <p role="status">If there is an account for <strong>{sentTo}</strong>, a link to choose a new password is on its way. It works for an hour.</p>
    {:else if asking && !auth.forgot_password && !isReset}
      <p>Ask whoever runs {serverName()}. An administrator can create a link for you to choose a new one, under <em>Administration, People</em>.</p>
      <p class="muted small">Is that you? Run <code>wobbo reset-password</code> with your email address on the server.</p>
    {:else if hasForm}
      {#if asking && !isReset}<p class="muted">Get a link by email to choose a new one.</p>{/if}
      <form onsubmit={submit} bind:this={form}>
        {#if askingCode && !register}
          <p class="muted">{backup ? 'Use one of the codes that you saved when you set this up. Each works once.' : 'Your authenticator app shows it.'}</p>
          {#key backup}<label class="stack">{backup ? 'Backup code' : 'Code'}<input class="field" name="code" required maxlength="20" inputmode={backup ? 'text' : 'numeric'} autocomplete="one-time-code" autocapitalize="off" spellcheck="false" bind:value={code} /></label>{/key}
        {:else if isConfirm}
          {#if confirming!.new}<input class="visually-hidden" type="text" autocomplete="username" value={confirming!.email} readonly tabindex="-1" aria-hidden="true" />{/if}
        {:else if choosing}
          <!-- So that password managers know which one to update. -->
          <input class="visually-hidden" type="text" autocomplete="username" value={resetting!.email} readonly tabindex="-1" aria-hidden="true" />
        {:else}
          {#if register}<label class="stack">Name<input class="field" required maxlength="100" autocomplete="name" bind:value={name} /></label>{/if}
          <label class="stack">Email<input class="field" type="email" required autocomplete="username" bind:value={email} /></label>
        {/if}
        {#if (register && !mailsLink && !isConfirm) || choosing || (isConfirm && confirming!.new)}
          <NewPassword label={choosing ? 'New password' : 'Password'} personal={choosing ? [resetting!.name, resetting!.email] : isConfirm ? [confirming!.name, confirming!.email] : [name, email]} bind:value={password} bind:this={newPassword} />
          {#if choosing && resetting!.two_step}<label class="stack">Code from your authenticator app, or a backup code<input class="field" name="code" required maxlength="20" autocomplete="one-time-code" autocapitalize="off" spellcheck="false" bind:value={code} /></label>{/if}
          {#if choosing}<LockOut bind:checked={revokeKeys} />{/if}
        {:else if !asking && !askingCode && !register && !isConfirm}
          <label class="stack">Password<input class="field" type="password" required autocomplete="current-password" bind:value={password} /></label>
        {/if}
        <button class="btn primary" disabled={busy}>{choosing ? 'Save password' : isConfirm ? (confirming!.new ? 'Create account' : 'Use this address') : mailsLink ? 'Send me a link' : auth.needs_setup ? 'Create administrator account' : register ? 'Create account' : asking ? 'Send link' : 'Sign in'}</button>
      </form>
    {/if}
    {#if askingCode && !register && hasForm}
      <button type="button" class="link small" onclick={() => { backup = !backup; code = error = '' }}>{backup ? 'Use my authenticator app' : 'Use a backup code'}</button>
      <button type="button" class="link small" onclick={() => { askingCode = backup = false; code = password = error = '' }}>Back to signing in</button>
      {#if backup}<p class="muted small">Lost those too? An administrator can turn this off for you.</p>{/if}
    {/if}
    {#if auth.sso && !onlyDemo && !isReset && !isConfirm && !leaving && !asking && !askingCode}
      {#if auth.password_login}<p class="or muted small">or</p>{/if}
      <a class={['btn sso', { primary: !auth.password_login }]} href={ssoLink(signedOut && !isInvite && !isApp ? '/' : location.pathname + location.search + location.hash)}>{auth.sso_button}</a>
    {/if}
    {#if (isReset && !opening && !choosing) || (isConfirm && !opening && !(confirming && !expired))}
      <a class={['link small', { btn: expired && (isConfirm || !auth.forgot_password) }]} href="/">{store.user ? 'Go to your tasks' : 'Go to the sign-in page'}</a>
    {/if}
    {#if auth.password_login && !onlyDemo && !register && !isReset && !isConfirm && !leaving && !opening && !askingCode}
      <button type="button" class="link small" onclick={() => { forgot = !forgot; sentTo = ''; error = '' }}>{asking ? 'Back to signing in' : 'Forgot your password?'}</button>
    {/if}
    {#if auth.password_login && !onlyDemo && !auth.needs_setup && canCreate && !isReset && !isConfirm && !asking && !opening && !askingCode}
      <button type="button" class="link small" onclick={() => { creating = !creating; sentTo = error = '' }}>
        {register ? 'I already have an account' : 'Create an account'}
      </button>
    {:else if !canCreate && !demo && !isInvite && !isReset && !isConfirm && !asking && !auth.sso && !auth.maintenance && !auth.needs_setup}
      <p class="new muted small">New here? You need an invite from the administrator.</p>
    {/if}
  </main>
</div>

<style>
  .first { display: flex; gap: 11px; padding: 11px 13px; border-radius: 11px; background: var(--accent-soft); font-size: 14.5px; line-height: 1.45; }
  .first :global(svg) { flex: none; margin-top: 1px; color: var(--accent); }
  /* Keeps the form close to the view on very wide screens. */
  .welcome { --side: clamp(24px, 7vw, 110px); position: relative; display: grid; grid-template-columns: 1fr minmax(360px, 420px); align-items: center; gap: 48px; min-height: 100dvh; padding: 40px max(var(--side), (100vw - 1480px) / 2) 40px var(--side); overflow: hidden; }
  .view { min-width: 0; align-self: start; }
  .greeting { position: relative; padding-top: 6vh; font-size: 18px; }
  .back { position: relative; display: flex; align-items: center; gap: 6px; width: fit-content; max-width: 100%; margin-left: -4px; padding: 8px 15px 8px 10px; border-radius: 99px; background: color-mix(in srgb, currentColor 11%, transparent); color: inherit; font-size: 15px; font-weight: 600; transition: background 0.15s; }
  .back:hover { background: color-mix(in srgb, currentColor 20%, transparent); }
  .back :global(svg) { flex: none; }
  .back span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
  .or, .new { text-align: center; }
  .btn.link { justify-self: stretch; text-align: center; }
  .link { justify-self: center; }
  @media (max-width: 860px) {
    /* The form at the bottom, near the thumbs, and the view in what is left. */
    .welcome { grid-template: minmax(270px, 1fr) auto / 1fr; gap: 0; padding: 0; }
    .view { position: relative; align-self: stretch; }
    .greeting { padding: 36px 24px 0; font-size: 16px; }
    .back { top: calc(14px + env(safe-area-inset-top)); margin: 0 16px; max-width: calc(100% - 32px); }
    .back + .greeting { padding-top: 30px; }
    .hello { margin-bottom: 6px; }
    main { width: 100%; max-width: 480px; justify-self: center; gap: 18px; padding: 30px 24px calc(32px + env(safe-area-inset-bottom)); margin-top: -22px; border-radius: 24px 24px 0 0; }
  }
  @media (min-width: 540px) and (max-width: 860px) {
    .greeting { padding: 56px 48px 0; }
    .back { top: 24px; margin: 0 40px; }
    .back + .greeting { padding-top: 44px; }
    main { padding: 40px 38px 38px; margin-bottom: 56px; border-radius: 24px; }
  }
  /* A phone on its side has no room for the form below the view. */
  @media (min-width: 560px) and (max-width: 960px) and (max-height: 500px) {
    .welcome { grid-template: auto / 1fr minmax(300px, 380px); gap: 24px; padding: 16px max(20px, env(safe-area-inset-right)) 16px max(24px, env(safe-area-inset-left)); }
    /* Behind all of it. */
    .view { position: static; min-width: auto; }
    .greeting, .back + .greeting { padding: 12px 0 0; }
    .back { top: 0; margin: 0 0 0 -4px; max-width: max(150px, 100vw - 460px); }
    main { gap: 12px; margin: 0; padding: 14px 24px 20px; border-radius: 20px; }
    main > :global(.mascot) { zoom: 0.6; }
    form { gap: 12px; }
  }
  .error { color: var(--danger); font-weight: 600; }
</style>
