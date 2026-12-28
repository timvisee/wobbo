<script lang="ts">
  import { untrack } from 'svelte'
  import { saveLabel } from '../lib/actions'
  import { cleanLabel, labelSettings } from '../lib/store.svelte'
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

  function submit(event: SubmitEvent) {
    event.preventDefault()
    const cleaned = cleanLabel(name)
    if (!cleaned) return
    saveLabel({ name: cleaned, color, favorite }, previous)
    onclose()
    onsaved?.(cleaned)
  }
</script>

<Modal title={previous ? 'Edit label' : 'New label'} {onclose} width={400}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="60" bind:value={name} /></label>
    {#if previous && cleanLabel(name) !== previous}
      <p class="small muted">Renames it on all tasks, also for others in projects you share.</p>
    {/if}
    <ColorPicker bind:value={color} />
    <label class="row"><input type="checkbox" bind:checked={favorite} />Show in favorites</label>
    <button class="btn primary">{previous ? 'Save' : 'Create label'}</button>
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
</style>
