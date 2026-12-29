<script lang="ts">
  import { PRIORITY_NAMES, priorityColor } from '../lib/theme.svelte'
  import Icon from './Icon.svelte'

  let { value, onpick }: { value: number; onpick: (priority: number) => void } = $props()
</script>

<div class="menu">
  {#each [1, 2, 3, 4] as priority}
    <button type="button" aria-pressed={priority === value} onclick={() => onpick(priority)}>
      <span style:color={priorityColor(priority)}><Icon name="flag" size={16} fill={priority < 4} /></span>
      {PRIORITY_NAMES[priority]}
      {#if priority === value}<span class="end"><Icon name="check" size={16} /></span>{/if}
    </button>
  {/each}
</div>
