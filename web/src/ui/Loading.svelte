<script lang="ts">
  import Empty from './Empty.svelte'

  /** `failed` tells that it won't come, and `retry` tries again. `small` is for a part of a page. `text` says what it waits for, and `count` how much there is so far. */
  let { failed = false, small = false, text, count, retry }: { failed?: boolean; small?: boolean; text?: string; count?: number; retry?: () => unknown } = $props()

  let trying = $state(false)
  async function again() {
    if (trying) return
    trying = true
    await retry?.()
    trying = false
  }
  /** By itself once the connection is back, which can still fail at first. */
  async function returned() {
    for (const wait of [0, 1500, 5000]) {
      await new Promise((done) => setTimeout(done, wait))
      if (!failed || !retry) return
      await again()
    }
  }
</script>

<svelte:window ononline={returned} />

{#if failed && !trying}<Empty icon="offline" title="This couldn’t be loaded" text={retry ? undefined : 'Open the page again to retry.'} />
  {#if retry}<button type="button" class="btn" onclick={again}>Try again</button>{/if}
{:else}<div class={{ small, told: text }} role="progressbar" aria-label={text ?? 'Loading'}><span></span>{#if text}<p>{text}</p>{/if}{#if count}<b>{count.toLocaleString('en')}</b>{/if}</div>{/if}

<style>
  .btn { display: block; margin: -48px auto 40px; }
  /* Only when it takes a moment, as something that flashes by looks slower. */
  div { display: grid; place-items: center; padding: 72px 20px; animation: appear 0.2s 0.35s both; }
  .small { justify-items: start; padding: 14px 4px; }
  .told { gap: 14px; padding: 44px 20px; }
  .told.small { display: flex; align-items: center; gap: 10px; padding: 4px; }
  p { margin: 0; color: var(--muted); text-align: center; }
  .small p { flex: 1; text-align: left; }
  /* At the end of the line, so that it stays in its place while it grows. */
  b { font-weight: 500; font-variant-numeric: tabular-nums; }
  span { width: 28px; height: 28px; border: 3px solid color-mix(in srgb, var(--accent) 22%, transparent); border-top-color: var(--accent); border-radius: 50%; animation: turn 0.8s linear infinite; }
  .small span { flex: none; width: 20px; height: 20px; border-width: 2.5px; }
  @keyframes appear { from { opacity: 0; } }
  @keyframes turn { to { transform: rotate(1turn); } }
  @keyframes fade { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { span { animation: fade 2s ease-in-out infinite; } }
</style>
