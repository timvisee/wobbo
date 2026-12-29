<script lang="ts">
  // The top of a project, when that has a header. Takes the look apart from the
  // project, so it can be used where there is no account.
  import { isDrawing, type Look } from '../lib/looks'
  import HeaderArt from './HeaderArt.svelte'

  /** `picture` is the address of the image, once there is one. */
  let { look, color, picture }: { look: Look; color: string; picture?: string } = $props()
</script>

{#if look.header === 'image' && look.image}
  <div class="header" style:--c={color}>
    {#if picture}<img src={picture} alt="" draggable="false" style:object-position="50% {look.position ?? 50}%" />{/if}
  </div>
{:else if isDrawing(look.header)}
  <div class="header"><HeaderArt name={look.header} {color} /></div>
{/if}

<style>
  .header { height: var(--header, 132px); overflow: hidden; background: color-mix(in oklab, var(--c, transparent) 18%, var(--bg)); }
  img { display: block; width: 100%; height: 100%; object-fit: cover; }
  @media (max-width: 760px) { .header { height: var(--header, 92px); } }
</style>
