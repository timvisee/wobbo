<script lang="ts">
  // What happened to a task. Only loads once it is opened.
  import { slide } from 'svelte/transition'
  import { ago, describe, merge, who, type Page } from '../lib/activity'
  import { api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { project, store } from '../lib/store.svelte'
  import { connection, load } from '../lib/sync.svelte'
  import { showError } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  let { id }: { id: string } = $props()

  let open = $state(false)
  let loaded = $state.raw<Page>()
  let missing = $state(false)
  let now = $state(Date.now())
  const path = $derived(`/tasks/${id}/activity`)
  const context = $derived({ today: store.today, me: store.user?.id, projectName: (id: string) => project(id)?.name })
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches

  $effect(() => {
    if (!open) return
    // Load again whenever anything changes.
    void store.tasks
    void connection.loads
    void connection.online
    load<Page>(path)
      .then((page) => {
        if (page) loaded = merge(loaded, page)
        missing = !page
        now = Date.now()
      })
      .catch((error) => {
        missing = !loaded
        showError(error)
      })
  })
  $effect(() => {
    if (!open) return
    const timer = setInterval(() => (now = Date.now()), 30_000)
    return () => clearInterval(timer)
  })
  let loadingMore = $state(false)
  async function more() {
    loadingMore = true
    try {
      const older = await api<Page>('GET', `${path}?cursor=${encodeURIComponent(loaded!.next_cursor!)}`)
      loaded = { items: [...loaded!.items, ...older.items], next_cursor: older.next_cursor }
    } catch (error) {
      showError(error)
    }
    loadingMore = false
  }
</script>

<button type="button" class="toggle" aria-expanded={open} onclick={() => (open = !open)}>
  <span class={["arrow", { open }]}><Icon name="right" size={14} /></span>Activity
</button>
{#if open}
  <div class="activity" transition:slide={{ duration: still ? 0 : 150 }}>
    {#if !connection.online && loaded}<p class="small muted">From when you were last connected.</p>{/if}
    {#if loaded}
      <ul>
        {#each loaded.items as entry (entry.id)}
          <li><strong>{who(entry, store.user?.id)}</strong> {describe(entry, context)} <time class="small muted" datetime={new Date(entry.at).toISOString()} title={formatMoment(entry.at)}>{ago(entry.at, now, store.today)}</time></li>
        {:else}
          <li class="muted">Nothing happened to this task yet.</li>
        {/each}
      </ul>
      {#if loaded.next_cursor && connection.online}<button type="button" class="btn small" aria-busy={loadingMore} disabled={loadingMore} onclick={more}>Show more</button>{/if}
    {:else if missing}
      <p class="muted">You can see this when you’re connected again.</p>
    {:else}
      <Loading small />
    {/if}
  </div>
{/if}

<style>
  .toggle { display: inline-flex; align-items: center; justify-self: start; gap: 5px; margin: 14px 0 0 -4px; padding: 4px 8px 4px 2px; border-radius: 6px; color: var(--muted); font-size: 13px; font-weight: 600; }
  .toggle:hover { background: var(--bg-hover); color: var(--text); }
  .arrow { display: grid; transition: rotate 0.15s; }
  .arrow.open { rotate: 90deg; }
  @media (prefers-reduced-motion: reduce) { .arrow { transition: none; } }
  .activity { padding: 4px 0 6px 17px; font-size: 14px; }
  ul { display: grid; gap: 7px; margin: 4px 0; padding: 0; list-style: none; }
  li { overflow-wrap: anywhere; }
  strong { font-weight: 600; }
  time { white-space: nowrap; }
  .btn { margin-top: 6px; }
</style>
