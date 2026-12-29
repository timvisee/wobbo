<script lang="ts">
  // A link to scan with another device. Drawn here, no service gets to know it.
  import { outline, qr } from '../lib/qr'
  import Modal from './Modal.svelte'

  let { link, title, onclose }: { link: string; title: string; onclose: () => void } = $props()
  const rows = $derived(qr(link))
  /** The quiet space that scanners need. */
  const EDGE = 4
</script>

<Modal {title} width={380} {onclose}>
  <div class="content">
    {#if rows}
      <svg viewBox="{-EDGE} {-EDGE} {rows.length + 2 * EDGE} {rows.length + 2 * EDGE}" role="img" aria-label="QR code" shape-rendering="crispEdges"><path d={outline(rows)} /></svg>
      <p>Point the camera of a phone or tablet at this to open it there.</p>
    {:else}<p>This address is too long for a QR code. Copy the link instead.</p>{/if}
    <p class="small muted">Anyone who scans it has the link.</p>
  </div>
</Modal>

<style>
  .content { display: grid; justify-items: center; gap: 6px; padding: 10px 18px 20px; text-align: center; text-wrap: balance; }
  /* Always dark on white, as many cameras don't understand it the other way around. */
  svg { width: min(100%, 300px, 60dvh); margin-bottom: 8px; border-radius: 12px; background: #fff; fill: #000; }
</style>
