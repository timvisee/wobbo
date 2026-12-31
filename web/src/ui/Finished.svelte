<script lang="ts">
  // The end of something that took a while: a task that gets checked off.
  let { text }: { text: string } = $props()
</script>

<div role="status">
  <svg viewBox="0 0 48 48" width="64" height="64" fill="none" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <circle class="track" cx="24" cy="24" r="19" />
    <circle class="ring" cx="24" cy="24" r="19" pathLength="1" transform="rotate(-90 24 24)" />
    <path class="tick" d="M15 25l6.5 6.5L34 18" stroke-width="4.5" pathLength="1" />
  </svg>
  <p>{text}</p>
</div>

<style>
  div { display: grid; justify-items: center; gap: 16px; padding: 30px 20px 18px; }
  p { margin: 0; font-weight: 600; font-size: 17px; text-align: center; }
  svg { stroke: var(--accent); }
  .track { opacity: 0.2; }
  .ring { stroke-dasharray: 1; animation: draw 0.7s ease-in-out both; }
  .tick { stroke-dasharray: 1 2; animation: draw 0.3s 0.65s ease-out both, show 0.01s 0.65s both; }
  @keyframes draw { from { stroke-dashoffset: 1; } }
  @keyframes show { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .ring, .tick { animation: none; } }
</style>
