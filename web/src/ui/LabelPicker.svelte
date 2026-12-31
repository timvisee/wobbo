<script lang="ts">
  // Chooses labels in a form, with the same menu as in a task.
  import { labelColor } from '../lib/theme.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Popover from './Popover.svelte'

  /** `known` replaces all labels there are, and with `create` new ones can be typed. */
  let { value = $bindable(), label, known, create = true }: { value: string[]; label: string; known?: string[]; create?: boolean } = $props()
</script>

<Popover class="field label-picker" label="{label}: {value.join(', ') || 'none'}">
  {#snippet button()}
    <Icon name="label" size={16} />
    <span class="grow">{#each value as name (name)}<span class="name" style:color={labelColor(name)}>@{name}</span>{:else}<span class="muted">Choose labels</span>{/each}</span>
    <Icon name="down" size={14} />
  {/snippet}
  {#snippet children()}<LabelMenu {value} {known} {create} onchange={(labels) => (value = labels)} />{/snippet}
</Popover>

<style>
  :global(.label-picker) { display: flex; align-items: center; gap: 8px; width: 100%; text-align: left; font-weight: 400; cursor: pointer; }
  :global(.label-picker > svg) { flex: none; color: var(--muted); }
  .grow { display: flex; flex-wrap: wrap; gap: 2px 9px; min-width: 0; }
  .name { overflow-wrap: anywhere; font-weight: 500; }
</style>
