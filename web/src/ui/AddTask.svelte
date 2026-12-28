<script lang="ts">
  // An "Add task" button that turns into an editor in place.
  import Icon from './Icon.svelte'
  import TaskEditor, { type Defaults } from './TaskEditor.svelte'

  let { defaults, label = 'Add task' }: { defaults: Defaults; label?: string } = $props()
  let open = $state(false)
</script>

{#if open}
  <div class="editor"><TaskEditor {defaults} onclose={() => (open = false)} /></div>
{:else}
  <button type="button" onclick={() => (open = true)}><Icon name="plus" size={18} />{label}</button>
{/if}

<style>
  button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 2px; color: var(--muted); }
  button:hover { color: var(--accent); }
  .editor { margin: 8px 0; }
</style>
