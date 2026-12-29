<script lang="ts">
  // Covers everything while the server is closed. What was being typed is still
  // there afterwards.
  import { serverName } from '../lib/store.svelte'
  import { connection, synchronize } from '../lib/sync.svelte'
  import Icon from './Icon.svelte'

  let checking = $state(false)
  async function check() {
    checking = true
    await synchronize()
    checking = false
  }
</script>

<dialog aria-labelledby="closed" oncancel={(event) => event.preventDefault()} onclose={(event) => event.currentTarget.showModal()} {@attach (element) => element.showModal()}>
  <span class="badge"><Icon name="wait" size={34} /></span>
  <h1 id="closed">{serverName()} is taking a short break</h1>
  <p>{connection.closed}</p>
  <p class="muted small" role="status">
    {#if connection.waiting}{connection.waiting === 1 ? '1 change is' : `${connection.waiting} changes are`} safe on this device, and will be saved afterwards.{/if}
    This page continues by itself.
  </p>
  <button type="button" class="btn" disabled={checking} onclick={check}>Check now</button>
</dialog>

<style>
  dialog { inset: 0; width: 100vw; height: 100dvh; max-width: none; max-height: none; padding: 24px; border: 0; background: var(--bg); color: var(--text); }
  dialog[open] { display: grid; place-content: center; justify-items: center; gap: 14px; text-align: center; }
  p { max-width: 440px; text-wrap: balance; white-space: pre-wrap; overflow-wrap: anywhere; }
  .badge { display: grid; place-items: center; width: 84px; height: 84px; margin-bottom: 6px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  .btn { margin-top: 8px; }
</style>
