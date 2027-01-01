<script lang="ts">
  import { COLORS } from '../lib/theme.svelte'

  let { value = $bindable() }: { value: string } = $props()
</script>

<fieldset>
  <legend>Color</legend>
  {#each Object.entries(COLORS) as [name, color]}
    <input type="radio" name="color" aria-label={name} title={name} value={name} bind:group={value} style:--color={color} />
  {/each}
</fieldset>

<style>
  fieldset { border: 0; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 8px 14px; }
  /* Two rows that are easy to tap. */
  @media (hover: none) { fieldset { display: grid; grid-template-columns: repeat(5, 36px); justify-content: space-between; gap: 12px; } input { width: 36px !important; height: 36px !important; } }
  legend { font-weight: 600; font-size: 14px; padding-bottom: 6px; }
  input { appearance: none; width: 24px; height: 24px; margin: 0; border: 0; border-radius: 50%; background: var(--color); cursor: pointer; }
  input:checked { outline: 2px solid var(--color); outline-offset: 2px; }
  input:focus-visible { outline: 3px solid var(--text); outline-offset: 3px; }
</style>
