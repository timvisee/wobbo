<script lang="ts">
  import { plainOf } from '../lib/prose'
  import { SvelteSet } from 'svelte/reactivity'
  import { grouped, merge, who, type Entry, type Page } from '../lib/activity'
  import { api } from '../lib/api'
  import { formatPastDay, formatMoment, formatTime, localDate } from '../lib/dates'
  import { go, openTask } from '../lib/router.svelte'
  import { project, store } from '../lib/store.svelte'
  import { connection, load } from '../lib/sync.svelte'
  import { color } from '../lib/theme.svelte'
  import { showError } from '../lib/toasts.svelte'
  import Icon from '../ui/Icon.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import Empty from '../ui/Empty.svelte'
  import Loading from '../ui/Loading.svelte'

  let { projectId = '' }: { projectId?: string } = $props()

  let person = $state('')
  let loaded = $state.raw<Page>()
  let missing = $state(false)
  let loadingMore = $state(false)

  const query = $derived(`${new URLSearchParams({ ...(projectId && { project_id: projectId }), ...(person && { user_id: person }) })}`)
  const people = $derived.by(() => {
    const members = projectId ? (store.members[projectId] ?? []) : Object.values(store.members).flat()
    return [...new Map(members.map(({ id, name }) => [id, name]))].sort(([, a], [, b]) => a.localeCompare(b))
  })
  // Someone who isn't in the project that is picked next can't be chosen anymore.
  $effect(() => {
    if (person && !people.some(([id]) => id === person)) person = ''
  })
  const context = $derived({ today: store.today, me: store.user?.id, projectName: (id: string) => project(id)?.name })
  const days = $derived(Object.entries(Object.groupBy(loaded?.items ?? [], ({ at }) => localDate(at))).map(([day, entries]) => ({ day, groups: grouped(entries ?? [], context) })))
  /** Groups that show all of their tasks. */
  const open = new SvelteSet<string>()
  const timeOf = (at: number) => {
    const date = new Date(at)
    return formatTime(`${date.getHours()}:${date.getMinutes()}`)
  }

  let shown = ''
  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    void connection.loads
    void connection.online
    const wanted = query
    load<Page>(`/activity?${wanted}`)
      .then((page) => {
        if (wanted !== query) return
        if (page) loaded = shown === wanted ? merge(loaded, page) : page
        else if (shown !== wanted) loaded = undefined
        shown = wanted
        missing = !loaded
      })
      .catch((error) => {
        missing = !loaded
        showError(error)
      })
  })
  async function more() {
    const wanted = query
    loadingMore = true
    try {
      const older = await api<Page>('GET', `/activity?${wanted}&cursor=${encodeURIComponent(loaded!.next_cursor!)}`)
      if (wanted === query) loaded = { items: [...loaded!.items, ...older.items], next_cursor: older.next_cursor }
    } catch (error) {
      showError(error)
    }
    loadingMore = false
  }
  const show = (entry: Entry) => (entry.task === 'trash' ? go('/trash') : openTask(entry.task_id))
</script>

<div class="page">
  <header><h1>Activity</h1></header>
  <div class="row filters">
    <select class="field" aria-label="Project" value={projectId} onchange={(event) => go(`/activity/${event.currentTarget.value}`.replace(/\/$/, ''), true)}>
      <option value="">All projects</option>
      {#each store.projects as { id, name } (id)}<option value={id}>{name}</option>{/each}
    </select>
    {#if people.length > 1}
      <select class="field" aria-label="Person" bind:value={person}>
        <option value="">Everyone</option>
        {#each people as [id, name] (id)}<option value={id}>{id === store.user?.id ? `${name} (you)` : name}</option>{/each}
      </select>
    {/if}
  </div>
  {#if !connection.online && loaded}<p class="small muted">From when you were last connected.</p>{/if}

  {#snippet name(entry: Entry)}
    {#if entry.task === 'gone'}<span class="task">{plainOf(entry.content)}</span>
    {:else}<button type="button" class="task link" onclick={() => show(entry)}>{plainOf(entry.content)}</button>{/if}
    {#if entry.task === 'trash'}<span class="small muted">in the trash</span>{/if}
  {/snippet}
  {#each days as { day, groups } (day)}
    <h2>{formatPastDay(day, store.today)}</h2>
    <ul>
      {#each groups as { id, text, entries } (id)}
        {const entry = $derived(entries[0])}
        {const where = $derived(project(entry.project_id))}
        {const several = $derived(entries.length > 1)}
        <li>
          <Avatar id={entry.user?.id ?? entry.user?.name ?? '0'} name={entry.user?.name ?? '?'} size={26} />
          <div class="what">
            {#if entry.task_id && !several}{@render name(entry)}{/if}
            <p><strong>{who(entry, store.user?.id)}</strong> {text}</p>
            {#if several && open.has(id)}
              <div class="names">{#each entries as each (each.id)}<div>{@render name(each)}</div>{/each}</div>
            {/if}
            {#if several}
              <button type="button" class="fold small muted" aria-expanded={open.has(id)} onclick={() => (open.has(id) ? open.delete(id) : open.add(id))}>
                <span class="truncate">{open.has(id) ? 'Show less' : entries.map(({ content }) => plainOf(content)).join(', ')}</span><Icon name="right" size={14} />
              </button>
            {/if}
          </div>
          <div class="side small muted">
            <time datetime={new Date(entry.at).toISOString()} title={formatMoment(entry.at)}>{timeOf(entry.at)}</time>
            {#if !projectId && where}<span class="where"><span class="dot" style:background={color(where.color)}></span><span class="truncate">{where.name}</span></span>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    {#if missing}<Empty icon="offline" title="Not available right now" text="Activity can be seen offline once you have opened this page before." />
    {:else if loaded}<Empty icon="clock" title="No activity yet" text="Shows who adds, changes and completes tasks." />
    {:else}<Loading />{/if}
  {/each}
  {#if loaded?.next_cursor && connection.online}<button type="button" class="btn more" aria-busy={loadingMore} disabled={loadingMore} onclick={more}>Show more</button>{/if}
</div>

<style>
  .filters { gap: 8px; flex-wrap: wrap; margin-bottom: 6px; }
  .filters .field { width: auto; min-width: 0; max-width: 100%; flex: 0 1 200px; }
  @media (max-width: 760px) { .filters .field { flex: 1 1 130px; } }
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  ul { margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: flex-start; gap: 11px; padding: 10px 2px; border-bottom: 1px solid var(--line-soft); }
  .what { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .what p { margin: 1px 0 0; font-size: 14px; color: var(--muted); }
  .what strong { font-weight: 600; color: var(--text); }
  .task { text-align: left; font-weight: 500; color: var(--text); }
  .task.link:hover { text-decoration: underline; }
  .names { display: grid; gap: 4px; padding: 6px 0 2px; }
  .fold { display: flex; align-items: center; gap: 5px; max-width: 100%; padding: 3px 0; }
  .fold:hover { color: var(--text); }
  .fold > :global(svg) { flex: none; transform: rotate(90deg); }
  .fold[aria-expanded='true'] > :global(svg) { transform: rotate(-90deg); }
  .side { display: grid; justify-items: end; gap: 2px; max-width: 34%; padding-top: 2px; }
  .where { display: flex; align-items: center; gap: 6px; max-width: 100%; min-width: 0; }
  .more { margin-top: 14px; }
</style>
