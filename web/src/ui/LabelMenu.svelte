<script lang="ts">
  import { fold } from '../lib/fold'
  import { allLabels } from '../lib/store.svelte'
  import { labelColor } from '../lib/theme.svelte'
  import { announce } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    value: string[]
    onchange: (labels: string[]) => void
    /** What to choose from, instead of all labels. */
    known?: string[]
    create?: boolean
  }
  let { value, onchange, known, create = true }: Props = $props()
  const hint = $derived(create ? 'Find or create a label' : 'Find a label')

  let text = $state('')
  const typed = $derived(text.trim().replace(/^@/, '').replace(/\s+/g, '-'))
  const wanted = $derived(fold(typed))
  const options = $derived(
    [...new Set([...value, ...(known ?? allLabels())])].filter((label) => fold(label).includes(wanted)),
  )
  const same = $derived(options.find((label) => label.toLowerCase() === typed.toLowerCase()) ?? options.find((label) => fold(label) === wanted))
  /** What Enter picks. One that exists already is more likely than another that looks like it. */
  const first = $derived(typed ? (same ?? options.find((label) => fold(label).startsWith(wanted)) ?? options[0]) : undefined)
  function toggle(label: string) {
    announce(`${label} ${value.includes(label) ? 'removed' : 'added'}`)
    onchange(value.includes(label) ? value.filter((other) => other !== label) : [...value, label])
    text = ''
  }
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing) return
    event.preventDefault()
    if (typed && (first || create)) toggle(first ?? typed)
  }
</script>

<div class="menu">
  <input class="field" data-autofocus placeholder={hint} aria-label={hint} maxlength="60" bind:value={text} {onkeydown} />
  <div class="options">
    {#each options as label (label)}
      <button type="button" class={{ active: label === first }} aria-pressed={value.includes(label)} onclick={() => toggle(label)}>
        <span class="icon" style:color={labelColor(label)}><Icon name="label" size={16} /></span><span class="truncate">{label}</span>
        {#if value.includes(label)}<span class="end"><Icon name="check" size={16} /></span>{/if}
      </button>
    {/each}
    {#if typed && !same && create}
      <button type="button" class={{ active: !first }} onclick={() => toggle(typed)}><Icon name="plus" size={16} /> Create @{typed}</button>
    {/if}
  </div>
</div>

<style>
  .menu { width: 230px; }
  .icon { display: grid; flex: none; }
  .field { margin-bottom: 4px; }
  .options { max-height: 240px; overflow: auto; }
</style>
