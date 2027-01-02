<script lang="ts">
  // To open a demo account on another device, as it has no password.
  import { untrack } from 'svelte'
  import { copy } from '../lib/clipboard'
  import { demoLink } from '../lib/demo'
  import { devices } from '../lib/demo-account.svelte'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import QrCode from './QrCode.svelte'

  let code = $state('')
  let busy = $state(false)
  let scanning = $state(false)
  const email = $derived(store.user!.email)

  let section: HTMLElement
  /** Whether to point it out for a moment. */
  let shown = $state(false)
  $effect(() => {
    if (!devices.wanted) return
    devices.wanted = false
    untrack(() => {
      section.scrollIntoView({ block: 'nearest' })
      shown = true
      // That is what they came for.
      if (!code) void create()
    })
  })

  async function create() {
    busy = true
    code = (await request<{ code: string }>('POST', '/me/demo/code'))?.code ?? ''
    busy = false
  }
  async function copyText(text: string, name: string) {
    toast((await copy(text)) ? `${name} copied` : 'Your browser refused to copy it')
  }
</script>

<section class={{ shown }} bind:this={section} onanimationend={() => (shown = false)}>
  <h2><Icon name="phone" />Use this demo on another device</h2>
  <p class="muted">Open <code>{location.host}</code> there, or choose it as the server in the app. Then choose <em>Use my demo on this device</em>, and enter:</p>
  <dl>
    <div><dt>Demo address</dt><dd><code>{email}</code></dd><button type="button" class="link small" aria-label="Copy the address" onclick={() => copyText(email, 'Address')}>Copy</button></div>
    <div><dt>Sign-in code</dt>
      {#if code}<dd><code class="code">{code}</code></dd><button type="button" class="link small" aria-label="Copy the code" onclick={() => copyText(code, 'Code')}>Copy</button>
      {:else}<dd><button type="button" class="btn primary" disabled={busy} onclick={create}>Show a code</button></dd>{/if}
    </div>
  </dl>
  {#if code}
    <p class="muted small" role="status">It works once, for 10 minutes.</p>
    <div class="row"><button type="button" class="btn" onclick={() => (scanning = true)}>Show a QR code</button><button type="button" class="btn" disabled={busy} onclick={create}>New code</button></div>
  {/if}
</section>
{#if scanning}<QrCode title="Open your demo" link={demoLink(location.origin, email, code)} onclose={() => (scanning = false)} />{/if}

<style>
  section { margin-bottom: 38px; padding: 16px 18px 18px; border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--line)); border-radius: 12px; background: color-mix(in srgb, var(--accent) 6%, transparent); }
  .shown { animation: point 1.6s ease-out; }
  @keyframes point { 0%, 55% { box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 45%, transparent); } }
  h2 { display: flex; align-items: center; gap: 8px; margin-bottom: 3px; font-size: 17px; }
  h2 :global(svg) { color: var(--accent); }
  dl { margin: 12px 0 8px; }
  dl div { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-height: 42px; }
  dt { width: 110px; color: var(--muted); font-size: 14px; }
  dd { margin: 0; }
  code { padding: 3px 7px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-raised); font: 14px ui-monospace, monospace; overflow-wrap: anywhere; }
  .code { font-size: 20px; font-weight: 600; letter-spacing: 0.06em; }
  .row { margin-top: 10px; }
  /* The button stays next to what it copies. */
  @media (max-width: 600px) {
    dl div { margin-bottom: 8px; }
    dt { width: 100%; }
    dd { max-width: calc(100% - 52px); }
    dd code { display: inline-block; }
  }
</style>
