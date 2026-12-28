<script lang="ts">
  import { membersOf } from '../lib/store.svelte'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'

  let { projectId, value, onpick }: { projectId: string; value: string | null; onpick: (id: string | null) => void } = $props()
</script>

<div class="menu">
  {#each membersOf(projectId) as member (member.id)}
    <button type="button" onclick={() => onpick(member.id)}>
      <Avatar id={member.id} name={member.name} /><span class="truncate">{member.name}</span>
      {#if member.id === value}<span class="end"><Icon name="check" size={16} /></span>{/if}
    </button>
  {/each}
  {#if value}<hr /><button type="button" onclick={() => onpick(null)}>Unassign</button>{/if}
</div>
