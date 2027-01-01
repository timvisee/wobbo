<script lang="ts">
  import { untrack } from 'svelte'
  import { saveLabel } from '../lib/actions'
  import { allLabels, cleanLabel, labelSettings, store } from '../lib/store.svelte'
  import ColorPicker from './ColorPicker.svelte'
  import Modal from './Modal.svelte'

  interface Props {
    /** The label to change, or none for a new one. */
    name?: string
    onclose: () => void
    onsaved?: (name: string) => void
  }
  let { name: previous, onclose, onsaved }: Props = $props()

  const saved = untrack(() => (previous ? labelSettings(previous) : undefined))
  let name = $state(untrack(() => previous ?? ''))
  let color = $state(saved?.color ?? 'gray')
  let favorite = $state(saved?.favorite ?? false)

  const exists = $derived(!previous && store.labels.some((label) => label.name === cleanLabel(name)))

  /** The server puts both together then. */
  const joins = $derived(!!previous && cleanLabel(name) !== previous && allLabels().includes(cleanLabel(name)))

  function submit(event: SubmitEvent) {
    event.preventDefault()
    const cleaned = cleanLabel(name)
    if (!cleaned || exists) return
    // Those of the other one stay.
    const other = joins ? labelSettings(cleaned) : undefined
    saveLabel({ name: cleaned, color: other?.color ?? color, favorite: other?.favorite ?? favorite }, previous)
    onclose()
    onsaved?.(cleaned)
  }
</script>

<Modal title={previous ? 'Edit label' : 'New label'} {onclose} width={400}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="60" bind:value={name} /></label>
    {#if exists}<p class="small error" role="alert">You have a label with this name already.</p>{/if}
    {#if joins}
      <p class="small" role="status">You already have “{cleanLabel(name)}”. All tasks with “{previous}” get that label instead, also for others in projects you share. This can’t be undone.</p>
    {:else if previous && cleanLabel(name) !== previous}
      <p class="small muted">Renames it on all tasks, also for others in projects you share.</p>
    {/if}
    <!-- The other one keeps its own. -->
    {#if !joins}
      <ColorPicker bind:value={color} />
      <label class="row"><input type="checkbox" bind:checked={favorite} />Show in favorites</label>
    {/if}
    <button class="btn primary" disabled={exists}>{joins ? 'Join labels' : previous ? 'Save' : 'Create label'}</button>
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  p { margin: 0; }
  .error { color: var(--danger); }
</style>
