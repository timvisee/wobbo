<script lang="ts">
  // An "Add task" button that turns into an editor in place.
  import { tick } from 'svelte'
  import Icon from './Icon.svelte'
  import TaskEditor, { type Defaults } from './TaskEditor.svelte'

  interface Props { defaults: Defaults; label?: string; small?: boolean }
  let { defaults, label = 'Add task', small = false }: Props = $props()
  let open = $state(false)
  let button = $state<HTMLElement>()

  async function close() {
    open = false
    await tick()
    button?.focus({ preventScroll: true })
  }
</script>

{#if open}
  <div class="editor"><TaskEditor {defaults} onclose={close} /></div>
{:else}
  <button type="button" class={{ small }} bind:this={button} onclick={() => (open = true)}><Icon name="plus" size={small ? 15 : 18} />{label}</button>
{/if}

<style>
  button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 2px; color: var(--muted); }
  button:hover { color: var(--accent); }
  .small { width: auto; gap: 6px; padding: 4px 0; }
  .editor { margin: 8px 0; }
  @media (hover: none) { button, .small { padding-block: 10px; } }
</style>
