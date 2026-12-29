<script lang="ts">
  import Empty from './Empty.svelte'

  /** `failed` tells that it won't come. `small` is for a part of a page. */
  let { failed = false, small = false }: { failed?: boolean; small?: boolean } = $props()
</script>

{#if failed}<Empty icon="offline" title="This couldn’t be loaded" text="Open the page again to retry." />
{:else}<div class={{ small }} role="progressbar" aria-label="Loading"><span></span></div>{/if}

<style>
  /* Only when it takes a moment, as something that flashes by looks slower. */
  div { display: grid; place-items: center; padding: 72px 20px; animation: appear 0.2s 0.35s both; }
  .small { justify-items: start; padding: 14px 4px; }
  span { width: 28px; height: 28px; border: 3px solid color-mix(in srgb, var(--accent) 22%, transparent); border-top-color: var(--accent); border-radius: 50%; animation: turn 0.8s linear infinite; }
  .small span { width: 20px; height: 20px; border-width: 2.5px; }
  @keyframes appear { from { opacity: 0; } }
  @keyframes turn { to { transform: rotate(1turn); } }
  @keyframes fade { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { span { animation: fade 2s ease-in-out infinite; } }
</style>
