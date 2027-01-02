<script lang="ts">
  // To open a demo account on another device, as it has no password.
  import { copy } from '../lib/clipboard'
  import { demoLink } from '../lib/demo'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import QrCode from './QrCode.svelte'

  let code = $state('')
  let busy = $state(false)
  let scanning = $state(false)
  const email = $derived(store.user!.email)

  async function create() {
    busy = true
    code = (await request<{ code: string }>('POST', '/me/demo/code'))?.code ?? ''
    busy = false
  }
  async function copyText(text: string, name: string) {
    toast((await copy(text)) ? `${name} copied` : 'Your browser refused to copy it')
  }
</script>

<section>
  <h2><Icon name="phone" />Use this demo on another device</h2>
  <p class="muted">Open <strong>{location.host}</strong> there, or choose it as the server in the app. Then choose <em>Use my demo on this device</em>, and enter:</p>
  <dl>
    <div><dt>Demo address</dt><dd>{email}</dd><button type="button" class="link small" aria-label="Copy the address" onclick={() => copyText(email, 'Address')}>Copy</button></div>
    <div><dt>Sign-in code</dt>
      {#if code}<dd class="code">{code}</dd><button type="button" class="link small" aria-label="Copy the code" onclick={() => copyText(code, 'Code')}>Copy</button>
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
  section { margin-bottom: 38px; }
  h2 { display: flex; align-items: center; gap: 8px; margin-bottom: 3px; font-size: 17px; }
  h2 :global(svg) { color: var(--accent); }
  dl { margin: 12px 0 8px; }
  dl div { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-height: 42px; }
  dt { width: 110px; color: var(--muted); font-size: 14px; }
  dd { margin: 0; overflow-wrap: anywhere; font-weight: 600; }
  .code { font: 600 20px ui-monospace, monospace; letter-spacing: 0.06em; }
  .row { margin-top: 10px; }
</style>
