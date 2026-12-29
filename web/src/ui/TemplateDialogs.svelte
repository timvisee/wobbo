<script lang="ts">
  // Opened from menus and dialogs that close when choosing something in them.
  import { templateDialog } from '../lib/template-actions.svelte'
  import SaveTemplate from './SaveTemplate.svelte'
  import UseTemplate from './UseTemplate.svelte'

  const open = $derived(templateDialog.open)
  const onclose = () => (templateDialog.open = null)
</script>

{#if open && 'save' in open}
  <SaveTemplate of={open.save} {onclose} />
{:else if open}
  <UseTemplate template={open.template} into={open.to} {onclose} />
{/if}
