<script lang="ts" module>
  import type { NoticePage } from '../lib/notices'

  /** Whether it's open. It can be opened from elsewhere, such as the search. */
  export const panel = $state({ open: false })

  /** Shown right away the next time that it opens. */
  let last = $state.raw<{ user: string; page: NoticePage }>()
</script>

<script lang="ts">
  // The bell with what others did, and what is due.
  import { onDestroy, untrack } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { merge } from '../lib/activity'
  import { api } from '../lib/api'
  import { formatDate, formatMoment, formatTime, localDate } from '../lib/dates'
  import { PROBLEMS, describeNotice, groupNotices, titleOf, without, type Notice, type NoticeGroup } from '../lib/notices'
  import { go, openTask } from '../lib/router.svelte'
  import { project, store } from '../lib/store.svelte'
  import { change, connection, load } from '../lib/sync.svelte'
  import { showError } from '../lib/toasts.svelte'
  import Avatar from './Avatar.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import Popover from './Popover.svelte'

  let { onopen }: { onopen: () => void } = $props()

  const count = $derived(store.unread?.length ?? 0)
  const label = $derived(count ? `Notifications, ${count > 99 ? 'more than 99' : count} unread` : 'Notifications')
  // Such as when the session ends, or it would open again by itself.
  onDestroy(() => (panel.open = false))
  let missing = $state(false)
  let loadingMore = $state(false)
  /** Read here, which the server may not know yet. */
  const readHere = new SvelteSet<string>()
  const isRead = ({ id, read_at }: Notice) => read_at !== null || readHere.has(id)
  const page = $derived(last?.user === store.user?.id ? last?.page : undefined)
  const groups = $derived(groupNotices(page?.items ?? [], isRead))

  $effect(() => {
    if (!panel.open) return
    // Load again whenever anything changes.
    void store.unread
    void connection.loads
    void connection.online
    const user = store.user!.id
    load<NoticePage>('/notices')
      .then((latest) => {
        missing = !latest && !page
        // Older ones that are shown stay.
        if (latest) last = { user, page: merge(untrack(() => page), latest) }
      })
      .catch(showError)
  })
  async function more() {
    if (!page) return
    loadingMore = true
    try {
      const older = await api<NoticePage>('GET', `/notices?cursor=${page.next_cursor}`)
      last = { user: store.user!.id, page: { items: [...page.items, ...older.items], next_cursor: older.next_cursor } }
    } catch (error) {
      showError(error)
    }
    loadingMore = false
  }

  function read(items: Notice[], body: object) {
    const unread = items.filter((item) => !isRead(item))
    if (!unread.length) return
    change('POST', '/notices/read', body, () => {
      for (const { id } of unread) readHere.add(id)
      store.unread = without(store.unread ?? [], unread.map((item) => item.task_id ?? item.project_id))
    })
  }
  function readAll() {
    if (!page?.items.length) return
    change('POST', '/notices/read', { until: page.items[0].id }, () => {
      for (const { id } of page.items) readHere.add(id)
      store.unread = []
    })
  }
  function show({ first, ids }: NoticeGroup, close: () => void) {
    // The server takes this many at once.
    read(page!.items.filter(({ id }) => ids.includes(id)), { ids: ids.slice(0, 200) })
    close()
    onopen()
    if (ids.length > 1) go('/assigned')
    else if (first.task_id) openTask(first.task_id)
    else if (PROBLEMS[first.kind]) go(PROBLEMS[first.kind]!)
    else go(`/project/${first.project_id}`)
  }
  function when(at: number) {
    const date = new Date(at)
    const day = localDate(at)
    return day === store.today ? formatTime(`${date.getHours()}:${date.getMinutes()}`) : formatDate(day, store.today)
  }
</script>

<Popover {label} bind:open={panel.open}>
  {#snippet button()}<span class="bell"><Icon name="bell" />{#if count}<span class="badge">{count > 99 ? '99+' : count}</span>{/if}</span>{/snippet}
  {#snippet children(close)}
    <div class="notices">
      <header>
        <h2 class="grow">Notifications</h2>
        {#if count}<button type="button" class="link small" onclick={readAll}>Mark all as read</button>{/if}
        <a class="icon-btn" href="/settings" title="Choose what to get on your devices" aria-label="Notification settings" onclick={() => { close(); onopen() }}><Icon name="settings" size={16} /></a>
      </header>
      <ul>
        {#each groups as group (group.first.id)}
          {const { first, ids, unread } = $derived(group)}
          {const where = $derived(first.task_id ? project(first.project_id) : undefined)}
          <li>
            <button type="button" class={{ unread }} onclick={() => show(group, close)}>
              {#if first.kind === 'due' || first.kind === 'turn' || first.kind in PROBLEMS}<span class={['mark', { problem: first.kind in PROBLEMS }]}><Icon name={first.kind === 'due' ? 'clock' : first.kind in PROBLEMS ? 'alert' : 'user'} size={16} /></span>
              {:else}<Avatar id={first.actor_id ?? first.actor ?? '0'} name={first.actor ?? '?'} size={28} />{/if}
              <span class="what">
                {#if ids.length > 1}
                  <strong>{ids.length} tasks</strong><span class="muted small text">{first.actor || 'Someone'} assigned these to you</span>
                {:else}
                  <strong class="text">{titleOf(first)}</strong><span class={['muted small text', { whole: first.kind in PROBLEMS }]}>{describeNotice(first, store.today)}</span>
                {/if}
                {#if where && !where.is_inbox && ids.length === 1}<span class="muted small truncate">{where.name}</span>{/if}
              </span>
              <span class="side muted small"><time datetime={new Date(first.at).toISOString()} title={formatMoment(first.at)}>{when(first.at)}</time>{#if unread}<span class="dot" role="img" aria-label="Unread"></span>{/if}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if !groups.length}
        {#if missing}<Empty icon="offline" title="Not available right now" text="They show up once you’re connected again." />
        {:else if page}<Empty mood="calm" title="All quiet" text="You’ll see it here when someone assigns you a task, comments or adds you to a project, and when a task is due." />
        {:else}<Loading />{/if}
      {/if}
      {#if page?.next_cursor && connection.online}<button type="button" class="btn more" aria-busy={loadingMore} disabled={loadingMore} onclick={more}>Show more</button>{/if}
    </div>
  {/snippet}
</Popover>

<style>
  .bell { position: relative; display: grid; }
  .badge { position: absolute; top: -6px; left: 9px; min-width: 16px; padding: 0 4px; border-radius: 8px; background: var(--accent); color: var(--on-accent); font-size: 10.5px; font-weight: 700; line-height: 16px; text-align: center; }
  .notices { width: min(390px, calc(100vw - 18px)); padding: 6px; }
  header { display: flex; align-items: center; gap: 8px; padding: 4px 4px 6px 10px; }
  h2 { font-size: 15px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li button { display: flex; align-items: flex-start; gap: 10px; width: 100%; padding: 9px 10px; border-radius: 8px; text-align: left; }
  li button:hover { background: var(--bg-hover); }
  .mark { display: grid; place-items: center; flex: none; width: 28px; height: 28px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  .mark.problem { background: color-mix(in srgb, var(--danger, #c0392b) 14%, transparent); color: var(--danger, #c0392b); }
  .what { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .what strong { font-weight: 500; }
  .unread .what strong { font-weight: 700; }
  .text { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
  .text.whole { display: block; }
  .side { display: grid; justify-items: end; gap: 6px; flex: none; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  .more { display: block; margin: 6px auto; }
</style>
