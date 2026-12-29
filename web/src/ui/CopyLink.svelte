<script lang="ts">
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import QrCode from './QrCode.svelte'

  interface Props {
    link: string
    label?: string
    /** What the link opens. Adds ways to get it on another device, for links that are meant for that. */
    opens?: string
  }
  let { link, label = 'Link', opens }: Props = $props()
  let input: HTMLInputElement
  let scanning = $state(false)
  /** The menu of a phone, with the people and apps to send it to. Needs HTTPS. */
  const canShare = 'share' in navigator && matchMedia('(pointer: coarse)').matches

  async function copy() {
    input.select()
    try {
      await navigator.clipboard.writeText(link)
    } catch {
      // The clipboard API only exists on HTTPS.
      document.execCommand('copy')
    }
    toast(`${label} copied`)
  }
  // It also fails when someone changes their mind.
  const share = () => navigator.share({ title: opens, url: link }).catch(() => {})
</script>

<div class="row">
  <input class="field" readonly value={link} aria-label={label} bind:this={input} onfocus={() => input.select()} />
  {#if opens}
    <button type="button" class="icon-btn" title="Show a QR code" aria-label="Show a QR code for {opens}" onclick={() => (scanning = true)}><Icon name="qr" size={20} /></button>
    {#if canShare}<button type="button" class="icon-btn" title="Send to someone" aria-label="Send {opens} to someone" onclick={share}><Icon name="share" size={20} /></button>{/if}
  {/if}
  <button type="button" class="btn primary" onclick={copy}>Copy</button>
</div>
{#if scanning && opens}<QrCode {link} title={opens} onclose={() => (scanning = false)} />{/if}

<style>
  .icon-btn { width: 36px; height: 36px; }
  .field { min-width: 0; }
</style>
