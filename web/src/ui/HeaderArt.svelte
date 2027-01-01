<script lang="ts">
  // Drawings for the top of a project, made of shades of one color and a few that
  // go with it. Decoration, so without a description. The middle and the bottom are
  // always in view.
  import { drawingOf, loadDrawing } from '../lib/headers.svelte'

  let { name, color }: { name: string; color: string } = $props()

  $effect.pre(() => void loadDrawing(name))
  const shapes = $derived(drawingOf(name))
</script>

<svg viewBox="0 0 1600 200" preserveAspectRatio="xMidYMax slice" aria-hidden="true" style:--c={color}>
  {#each shapes as [shade, d, opacity, width]}
    {#if width}<path class="line" {d} {opacity} stroke="var(--{shade})" stroke-width={width} />{:else}<path {d} {opacity} fill="var(--{shade})" />{/if}
  {/each}
</svg>

<style>
  svg {
    display: block; width: 100%; height: 100%;
    --near: light-dark(color-mix(in oklab, var(--c) 82%, #1d2b29), color-mix(in oklab, var(--c) 80%, #12161a));
    --mid: light-dark(color-mix(in oklab, var(--c) 68%, white), color-mix(in oklab, var(--c) 57%, #12161a));
    --far: light-dark(color-mix(in oklab, var(--c) 38%, white), color-mix(in oklab, var(--c) 38%, #12161a));
    --sky: light-dark(color-mix(in oklab, var(--c) 18%, white), color-mix(in oklab, var(--c) 22%, #12161a));
    --low: light-dark(color-mix(in oklab, var(--c) 11%, white), color-mix(in oklab, var(--c) 14%, #12161a));
    --paper: light-dark(#fffdf8, color-mix(in oklab, var(--c) 22%, #cfd0cb));
    --glow: light-dark(#ffe09a, #e8cf8b);
    --pop: light-dark(#f08a6c, #cf7459);
    background: linear-gradient(var(--sky), var(--low));
  }
  .line { fill: none; stroke-linecap: round; stroke-linejoin: round; }
</style>
