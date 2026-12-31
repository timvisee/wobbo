<script lang="ts">
  import { tick } from 'svelte'
  import { ACCENTS } from '../lib/settings.svelte'
  import Icon from './Icon.svelte'

  type Accent = keyof typeof ACCENTS
  /** `labelledby` is the ID of the element that says what the color is for. */
  let { value, labelledby, onchange }: { value: string; labelledby: string; onchange: (value: Accent) => unknown } = $props()
  const name = $props.id()
  let group: HTMLElement

  async function choose(accent: Accent) {
    await onchange(accent)
    await tick()
    // Saving can fail, and what is on screen is what counts.
    for (const input of group.querySelectorAll('input')) input.checked = input.value === value
  }
</script>

<div class="colors" role="radiogroup" aria-labelledby={labelledby} bind:this={group}>
  {#each Object.entries(ACCENTS) as [accent, title] (accent)}
    <label {title} data-accent={accent}><input type="radio" {name} value={accent} aria-label={title} checked={value === accent} onchange={() => choose(accent as Accent)} /><Icon name="check" size={16} /></label>
  {/each}
</div>

<style>
  .colors { display: flex; flex-wrap: wrap; gap: 9px; }
  label { position: relative; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: var(--accent); color: transparent; cursor: pointer; }
  label:has(:checked) { color: var(--on-accent); }
  label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  input { position: absolute; opacity: 0; pointer-events: none; }
  @media (max-width: 760px) { label { width: 38px; height: 38px; } }
</style>
