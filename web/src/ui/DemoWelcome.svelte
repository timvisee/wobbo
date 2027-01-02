<script lang="ts">
  // For visitors of a demo: open an account with examples, or one from another device.
  import { untrack } from 'svelte'
  import { isUnreachable, api } from '../lib/api'
  import { readDemoLink } from '../lib/demo'
  import { start } from '../lib/sync.svelte'

  let { demo, ondone }: { demo: { hours: number; name: string }; /** Right before the app opens. */ ondone: () => void } = $props()

  const given = readDemoLink(location.hash)
  // The code works once, so it shouldn't stay in the address.
  if (given) history.replaceState(history.state, '', location.pathname + location.search)
  let name = $state(untrack(() => demo.name))
  /** The first click selects the name that was made up, to type another one over it. */
  let isMadeUp = true
  function select({ currentTarget }: { currentTarget: HTMLInputElement }) {
    if (isMadeUp) currentTarget.select()
    isMadeUp = false
  }
  let email = $state(given?.email ?? '')
  let code = $state(given?.code ?? '')
  let elsewhere = $state(!!given)
  let busy = $state(false)
  let error = $state('')
  const stays = $derived(demo.hours % 24 || demo.hours < 48 ? `${demo.hours} hour${demo.hours === 1 ? '' : 's'}` : `${demo.hours / 24} days`)

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      if (elsewhere) await api('POST', '/auth/demo/code', { email, code })
      else await api('POST', '/auth/demo', { name, timezone: Intl.DateTimeFormat().resolvedOptions().timeZone })
      ondone()
      await start()
    } catch (failure) {
      error = (failure as Error).message
      if (isUnreachable(failure)) error += '. Check your connection, and try again.'
    }
    busy = false
  }
</script>

<form onsubmit={submit}>
  {#if elsewhere}
    <p class="muted">On the device where your demo is open, go to <strong>Settings, Account</strong>. It shows the address and a code.</p>
    <label class="stack">Demo address<input class="field" type="email" required autocomplete="off" bind:value={email} /></label>
    <label class="stack">Sign-in code<input class="field code" required maxlength="20" autocomplete="one-time-code" autocapitalize="characters" spellcheck="false" placeholder="XXXX-XXXX" bind:value={code} /></label>
  {:else}
    <p class="muted">Look around with an account of your own. It comes with examples, needs no email address, and is deleted after {stays}.</p>
    <label class="stack">What should I call you?<input class="field" maxlength="50" autocomplete="off" placeholder={demo.name} bind:value={name} oninput={() => (isMadeUp = false)} onclick={select} /></label>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <button class="btn primary" disabled={busy}>{elsewhere ? 'Open my demo' : busy ? 'Opening…' : 'Open a demo account'}</button>
  <button type="button" class="btn" disabled={busy} onclick={() => { elsewhere = !elsewhere; error = '' }}>{elsewhere ? 'Open a new demo instead' : 'Use my demo on this device'}</button>
</form>

<style>
  form { display: grid; gap: 14px; }
  label { gap: 6px; }
  .btn { padding: 11px; }
  .btn.primary { margin-top: 4px; }
  .btn:not(.primary) { border: 1px solid var(--line); }
  .code { font-family: ui-monospace, monospace; letter-spacing: 0.06em; }
  .code:not(:placeholder-shown) { text-transform: uppercase; }
  .error { color: var(--danger); font-weight: 600; }
</style>
