<script lang="ts">
  import { toast } from '../lib/toasts.svelte'

  let { link, label = 'Link' }: { link: string; label?: string } = $props()
  let input: HTMLInputElement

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
</script>

<div class="row">
  <input class="field" readonly value={link} aria-label={label} bind:this={input} onfocus={() => input.select()} />
  <button type="button" class="btn primary" onclick={copy}>Copy</button>
</div>
