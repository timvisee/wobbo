<script lang="ts" module>
  export interface Checked { address: string; name: string | null }
  /** Without the protocol, as people know it. */
  export const host = (address: string) => address.trim().replace(/^https?:\/\//, '')
</script>

<script lang="ts">
  // Finds another Wobbo by its address, and then asks for a key of it.
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'

  interface Props {
    address: string
    /** The other Wobbo, once it answered. */
    checked?: Checked
    token: string
    error: string
    busy: boolean
    purpose: 'sync' | 'import'
    /** About the key. */
    children: Snippet
  }
  let { address = $bindable(), checked = $bindable(), token = $bindable(), error = $bindable(), busy, purpose, children }: Props = $props()
</script>

<label class="stack">Address of the other Wobbo
  <span class="row address"><input class="field grow" required autocomplete="off" autocapitalize="off" spellcheck="false" inputmode="url" placeholder="wobbo.example.com" bind:value={address} oninput={() => { checked = undefined; token = error = '' }} disabled={busy} />
    {#if !checked}<button class="btn primary" aria-busy={busy} disabled={busy || !address.trim()}>Check</button>{/if}</span></label>
{#if checked}
  <p class="small found" role="status"><Icon name="check" size={16} />Found {checked.name ? `“${checked.name}”` : 'Wobbo'} at {host(checked.address)}</p>
  {#if checked.address.startsWith('http://')}<p class="small warning">This address doesn’t use HTTPS, so others on the network could read the key and your tasks. Only use it on a network that you trust.</p>{/if}
  <p class="small"><a class="link" href="{checked.address}/settings/api?add-key={purpose}&for={encodeURIComponent(location.host)}" target="_blank" rel="noopener noreferrer">Create an API key there</a>, and copy it to here.</p>
  {@render children()}
  <label class="stack">API key<input class="field" type="password" required autocomplete="off" spellcheck="false" data-1p-ignore data-lpignore="true" bind:value={token} disabled={busy} /></label>
{/if}

<style>
  p { margin: 0; }
  .stack { display: grid; }
  .field { width: 100%; margin-top: 6px; }
  .address { gap: 8px; margin-top: 6px; }
  .address .field { margin: 0; min-width: 0; }
  .found { display: flex; align-items: center; gap: 6px; overflow-wrap: anywhere; }
  .found :global(svg) { flex: none; color: var(--accent); }
  .warning { padding: 9px 12px; border-radius: 9px; background: color-mix(in oklab, var(--p2) 12%, transparent); }
</style>
