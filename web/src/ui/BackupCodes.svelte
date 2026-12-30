<script lang="ts">
  // Codes to sign in with after losing a phone. Shown once, so they have to be saved.
  import { serverName, store } from '../lib/store.svelte'
  import { toast } from '../lib/toasts.svelte'

  let { codes, saved = $bindable() }: { codes: string[]; saved: boolean } = $props()
  let field: HTMLTextAreaElement

  async function copy() {
    try {
      await navigator.clipboard.writeText(codes.join('\n'))
    } catch {
      // The clipboard API only exists on HTTPS.
      field.select()
      document.execCommand('copy')
    }
    toast('Backup codes copied')
  }
  function download() {
    const text = `Backup codes for ${store.user!.email} on ${serverName()}\n${location.origin}\nCreated ${store.today}. Each works once.\n\n${codes.join('\n')}\n`
    const url = URL.createObjectURL(new Blob([text], { type: 'text/plain' }))
    Object.assign(document.createElement('a'), { href: url, download: 'wobbo-backup-codes.txt' }).click()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
  }
</script>

<p>Without your phone you can only sign in with one of these codes. Each works once. Save them in a password manager or print them, <strong>they aren’t shown again</strong>.</p>
<textarea class="field" readonly rows="5" aria-label="Backup codes" bind:this={field} value={codes.reduce((text, code, i) => text + (i ? (i % 2 ? '   ' : '\n') : '') + code, '')}></textarea>
<div class="row"><button type="button" class="btn" onclick={copy}>Copy</button><button type="button" class="btn" onclick={download}>Download</button></div>
<label class="row"><input type="checkbox" bind:checked={saved} />I saved these codes</label>

<style>
  p { margin: 0; }
  .row { gap: 8px; }
  textarea { width: 100%; resize: none; font-family: ui-monospace, monospace; font-size: 15px; line-height: 1.7; text-align: center; }
</style>
