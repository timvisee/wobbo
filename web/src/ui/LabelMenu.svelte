<script lang="ts">
  import { allLabels } from '../lib/store.svelte'
  import { labelColor } from '../lib/theme.svelte'
  import Icon from './Icon.svelte'

  let { value, onchange }: { value: string[]; onchange: (labels: string[]) => void } = $props()

  let text = $state('')
  const typed = $derived(text.trim().replace(/^@/, '').replace(/\s+/g, '-'))
  const options = $derived(
    [...new Set([...value, ...allLabels()])].filter((label) => label.toLowerCase().includes(typed.toLowerCase())),
  )
  function toggle(label: string) {
    onchange(value.includes(label) ? value.filter((other) => other !== label) : [...value, label])
    text = ''
  }
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter') return
    event.preventDefault()
    if (typed) toggle(typed)
  }
</script>

<div class="menu">
  <input class="field" data-autofocus placeholder="Find or create a label" aria-label="Find or create a label" maxlength="60" bind:value={text} {onkeydown} />
  <div class="options">
    {#each options as label (label)}
      <button type="button" onclick={() => toggle(label)}>
        <span class="icon" style:color={labelColor(label)}><Icon name="label" size={16} /></span><span class="truncate">{label}</span>
        {#if value.includes(label)}<span class="end"><Icon name="check" size={16} /></span>{/if}
      </button>
    {/each}
    {#if typed && !options.includes(typed)}
      <button type="button" onclick={() => toggle(typed)}><Icon name="plus" size={16} /> Create @{typed}</button>
    {/if}
  </div>
</div>

<style>
  .menu { width: 230px; }
  .icon { display: grid; flex: none; }
  .field { margin-bottom: 4px; }
  .options { max-height: 240px; overflow: auto; }
</style>
