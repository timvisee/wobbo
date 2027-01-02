<script lang="ts">
  // Two-step sign-in: a code from an authenticator app after the password.
  import { api } from '../lib/api'
  import { outline, qr } from '../lib/qr'
  import { serverName, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import BackupCodes from './BackupCodes.svelte'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  const user = $derived(store.user!)
  let left = $state<number>()
  $effect(() => {
    if (user.two_step) api<{ codes_left: number }>('GET', '/me/two-step').then(({ codes_left }) => (left = codes_left)).catch(() => {})
  })

  let doing = $state<'set-up' | 'codes' | 'off'>()
  let step = $state<'confirm' | 'scan' | 'save' | 'try'>('confirm')
  let password = $state('')
  let code = $state('')
  let secret = $state('')
  let codes = $state<string[]>([])
  let saved = $state(false)
  let error = $state('')
  let busy = $state(false)
  const TITLES = { 'set-up': 'Set up two-step sign-in', codes: 'New backup codes', off: 'Turn off two-step sign-in?' }

  const link = $derived.by(() => {
    const [name, email] = [serverName(), user.email].map(encodeURIComponent)
    return `otpauth://totp/${name}:${email}?secret=${secret}&issuer=${name}`
  })
  const rows = $derived(secret ? qr(link) : undefined)
  /** The quiet space that scanners need. */
  const EDGE = 4

  function open(what: typeof doing) {
    doing = what
    step = 'confirm'
    password = code = secret = error = ''
    codes = []
    saved = false
  }
  /** The secret and codes shouldn't stay around. */
  const close = () => open(undefined)
  /** The old codes stop working then, so the new ones have to be seen. */
  const renewing = $derived(busy && doing === 'codes')
  function onclose({ target }: Event) {
    if (renewing) return (target as HTMLDialogElement).showModal()
    if (step !== 'save' || doing !== 'codes' || saved) return close()
    error = 'Save these codes first. The ones from before don’t work anymore.'
    ;(target as HTMLDialogElement).showModal()
  }

  async function ask<T>(method: string, path: string, body: object) {
    busy = true
    error = ''
    const result = await request<T>(method, path, body, (failure) => (error = failure.message))
    busy = false
    return result
  }
  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (step === 'scan') step = 'save'
    else if (step === 'save') {
      if (doing === 'set-up') step = 'try'
      else close()
    } else if (step === 'try') {
      if (!(await ask('PUT', '/me/two-step', { code }))) return
      close()
      toast('Two-step sign-in is on')
    } else if (doing === 'set-up') {
      const started = await ask<{ secret: string; codes: string[] }>('POST', '/me/two-step', { password })
      if (!started) return
      ;({ secret, codes } = started)
      step = 'scan'
    } else if (doing === 'codes') {
      const renewed = await ask<{ codes: string[] }>('POST', '/me/two-step/codes', { password, code })
      if (!renewed) return
      codes = renewed.codes
      left = codes.length
      step = 'save'
    } else {
      if (!(await ask('POST', '/me/two-step/off', { password, code }))) return
      close()
      toast('Two-step sign-in is off')
    }
    password = ''
  }
  const focus = (element: HTMLElement) => element.focus()
</script>

<section>
  <h2><Icon name="shield" />Two-step sign-in</h2>
  {#if user.two_step}
    <p class="muted">On. After your password, signing in takes a code from your authenticator app.</p>
    {#if left !== undefined}<p class={left < 3 ? 'few' : 'muted'}>{left ? `${left} backup ${left === 1 ? 'code' : 'codes'} left.` : 'You have no backup codes left.'} {#if left < 3}Create new ones, or you can’t get in without your phone.{/if}</p>{/if}
    <div class="row buttons">
      <button type="button" class="btn" onclick={() => open('codes')}>New backup codes</button>
      <button type="button" class="btn" onclick={() => open('off')}>Turn off</button>
    </div>
  {:else}
    <div class="row line">
      <p class="muted grow">Also ask for a code from an app on your phone when you sign in with your password. Then knowing your password isn’t enough.</p>
      <button type="button" class="btn" onclick={() => open('set-up')}>Set up</button>
    </div>
  {/if}
</section>

{#if doing}
  <Modal title={TITLES[doing]} width={440} {onclose}>
    <form onsubmit={submit}>
      {#if step === 'confirm'}
        <input type="text" hidden autocomplete="username" value={user.email} />
        {#if doing === 'set-up'}<p class="muted">You need an authenticator app on your phone, or a password manager that has one.</p>
        {:else if doing === 'codes'}<p class="muted">Your current backup codes stop working.</p>
        {:else}<p class="muted">From then on your password is enough to sign in.</p>{/if}
        <label class="stack">Your password, to confirm<input class="field" type="password" required autocomplete="current-password" bind:value={password} data-autofocus {@attach focus} /></label>
        {#if doing !== 'set-up'}<label class="stack">Code from your app, or a backup code<input class="field" required maxlength="20" autocomplete="one-time-code" autocapitalize="off" spellcheck="false" bind:value={code} /></label>{/if}
      {:else if step === 'scan'}
        <p>Scan this with your authenticator app.</p>
        {#if rows}<svg viewBox="{-EDGE} {-EDGE} {rows.length + 2 * EDGE} {rows.length + 2 * EDGE}" role="img" aria-label="QR code for your authenticator app" shape-rendering="crispEdges"><path d={outline(rows)} /></svg>{/if}
        <p class="muted small">On your phone now? <a class="link" href={link}>Open your app</a>, or copy this key into it:</p>
        <CopyLink link={secret} label="Key" />
      {:else if step === 'save'}
        <BackupCodes {codes} bind:saved />
      {:else}
        <p>Enter the code that your app shows now, to check that it works.</p>
        <label class="stack">Code<input class="field code" required inputmode="numeric" maxlength="9" autocomplete="one-time-code" bind:value={code} {@attach focus} /></label>
      {/if}
      {#if error}<p class="error small" role="alert">{error}</p>{/if}
      <div class="row end">
        {#if step === 'save' && doing === 'set-up'}<button type="button" class="btn" onclick={() => (step = 'scan')}>Back</button>
        {:else if step === 'try'}<button type="button" class="btn" onclick={() => { step = 'save'; error = '' }}>Back</button>
        {:else if step !== 'save'}<button type="button" class="btn" disabled={renewing} onclick={close}>Cancel</button>{/if}
        <button class={['btn', doing === 'off' ? 'danger' : 'primary']} disabled={busy || (step === 'save' && !saved)}>{doing === 'off' ? 'Turn off' : step === 'try' ? 'Turn on' : step === 'save' && doing === 'codes' ? 'Done' : step === 'confirm' && doing === 'codes' ? 'Create new codes' : 'Continue'}</button>
      </div>
    </form>
  </Modal>
{/if}

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  .line { flex-wrap: wrap; gap: 10px 20px; }
  .line .grow { flex-basis: 260px; }
  .buttons { gap: 8px; margin-top: 12px; }
  .few, .error { color: var(--danger); }
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  form p { margin: 0; }
  .end { justify-content: flex-end; gap: 8px; }
  .code { font-size: 20px; letter-spacing: 0.2em; }
  /* Always dark on white, as many cameras don't understand it the other way around. */
  form > svg { justify-self: center; width: min(100%, 230px, 40dvh); border-radius: 12px; background: #fff; fill: #000; }
</style>
