<script lang="ts">
  // Picks one of everyone here. There can be very many, so the server searches.
  import { ask, type People } from '../../lib/admin'
  import { fold } from '../../lib/fold'
  import Avatar from '../Avatar.svelte'
  import Icon from '../Icon.svelte'
  import Popover from '../Popover.svelte'
  import type { Person } from './shared.svelte'
  import Loading from '../Loading.svelte'

  let { value = $bindable(), label }: { value?: Person; label: string } = $props()

  let open = $state(false)
  let query = $state('')
  /** With what was searched for. */
  let found = $state.raw<People & { wanted: string }>()
  let loading = $state(false)
  /** Leaves out others right away, or people would move while about to click one. */
  const shown = $derived(found?.wanted === query ? found.users : (found?.users ?? []).filter(({ name, email }) => fold(`${name} ${email}`).includes(fold(query.trim()))))
  $effect(() => {
    if (!open) {
      query = ''
      return
    }
    const wanted = query
    loading = true
    const timer = setTimeout(async () => {
      const result = await ask<People>('GET', `/admin/users?limit=8&sort=${wanted ? 'name' : 'active'}&q=${encodeURIComponent(wanted)}`)
      if (wanted !== query) return
      loading = false
      if (result) found = { ...result, wanted }
    }, wanted ? 200 : 0)
    return () => clearTimeout(timer)
  })
</script>

<Popover class="field picker-btn" label="{label}: {value?.name ?? 'Everyone'}" bind:open>
  {#snippet button()}<span class="truncate">{value?.name ?? 'Everyone'}</span><Icon name="down" size={14} />{/snippet}
  {#snippet children(close)}
    <div class="panel">
      <input class="field" type="search" data-autofocus placeholder="Name or email address" aria-label="Find someone" bind:value={query} />
    </div>
    <div class="menu">
      {#if !query}<button type="button" onclick={() => { value = undefined; close() }}><Icon name="users" size={18} />Everyone{#if !value}<span class="end"><Icon name="check" size={16} /></span>{/if}</button>{/if}
      {#each shown as { id, name, email } (id)}
        <button type="button" onclick={() => { value = { id, name }; close() }}>
          <Avatar {id} {name} /><span class="who"><span class="truncate">{name}</span><span class="small muted truncate">{email}</span></span>
          {#if id === value?.id}<span class="end"><Icon name="check" size={16} /></span>{/if}
        </button>
      {/each}
    </div>
    {#if loading && !shown.length}<Loading small />
    {:else if found?.wanted === query && !found.users.length}<p class="small muted">Nobody matches this</p>
    {:else if found?.wanted === query && found.total > found.users.length}<p class="small muted">{(found.total - found.users.length).toLocaleString()} more, type to find them</p>{/if}
  {/snippet}
</Popover>

<style>
  :global(.picker-btn) { display: inline-flex; align-items: center; justify-content: space-between; gap: 8px; width: auto; max-width: 220px; min-width: 120px; }
  .panel { width: 270px; padding: 9px 9px 0; }
  .menu { max-width: 270px; }
  .who { display: grid; min-width: 0; line-height: 1.3; text-align: left; }
  p { padding: 0 14px 10px; }
</style>
