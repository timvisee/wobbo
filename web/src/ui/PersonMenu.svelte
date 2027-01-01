<script lang="ts">
  import { MANY, findPeople } from '../lib/people'
  import { membersOf } from '../lib/store.svelte'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'

  let query = $state('')
  let { projectId, value, onpick }: { projectId: string; value: string | null; onpick: (id: string | null) => void } = $props()
  const members = $derived(membersOf(projectId))
  const found = $derived(findPeople(members, query))
</script>

{#if members.length > MANY}<div class="find"><input class="field" type="search" data-autofocus placeholder="Find someone" aria-label="Find someone" bind:value={query}
  onkeydown={(event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); if (query.trim() && found.shown.length) onpick(found.shown[0].id) } }} /></div>{/if}
<div class="menu">
  {#each found.shown as member, i (member.id)}
    <button type="button" class={{ active: query.trim() && i === 0 }} aria-pressed={member.id === value} onclick={() => onpick(member.id)}>
      <Avatar id={member.id} name={member.name} /><span class="truncate">{member.name}</span>
      {#if member.id === value}<span class="end"><Icon name="check" size={16} /></span>{/if}
    </button>
  {/each}
  {#if found.more}<p class="small muted">{found.more} more, type to find them</p>{:else if !found.shown.length}<p class="small muted">Nobody matches this</p>{/if}
  {#if value}<hr /><button type="button" onclick={() => onpick(null)}>Unassign</button>{/if}
</div>

<style>
  .find { padding: 9px 9px 0; }
  p { padding: 4px 9px; }
</style>
