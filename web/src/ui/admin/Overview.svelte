<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, type Backup, type Job, type Options, type ShownOptions } from '../../lib/admin'
  import { localDate } from '../../lib/dates'
  import { checkHealth, type Count, type ServerInfo } from '../../lib/health'
  import { store } from '../../lib/store.svelte'
  import { connection } from '../../lib/sync.svelte'
  import { DEFAULT_KIND, KINDS, type Kind } from './kinds'
  import Heatmap from '../Heatmap.svelte'
  import PersonPicker from './PersonPicker.svelte'
  import type { Person } from './shared.svelte'
  import Health from './Health.svelte'
  import Icon from '../Icon.svelte'
  import Loading from '../Loading.svelte'

  interface Statistics {
    /** Not this moment, if they take long to count. */
    at: number
    counts: Record<Count, number>
    server: ServerInfo
  }
  let statistics = $state.raw<Statistics>()
  const count = $derived(statistics?.counts)
  const server = $derived(statistics?.server)
  let jobs = $state.raw<{ jobs: Job[]; backups: Backup[] }>()
  let options = $state.raw<Options>()
  let activity = $state.raw<[number, Kind, number][]>()
  let who = $state<Person>()
  let failed = $state(false)
  let kind = $state<Kind | 'all'>(DEFAULT_KIND)

  function loadCounts() {
    const midnight = new Date(`${store.today}T00:00`).getTime()
    return ask<Statistics>('GET', `/admin/statistics?today=${midnight}`).then((result) => { statistics = result ?? statistics; failed = !statistics })
  }
  $effect(() => void loadCounts())
  // The page waits for these, or the rest would move down a moment later.
  let ready = $state(false)
  const load = () => Promise.all([ask<typeof jobs>('GET', '/admin/jobs'), ask<ShownOptions>('GET', '/admin/options')]).then(([work, shown]) => {
    jobs = work
    options = shown?.options
    ready = true
  })
  void load()
  $effect(() => {
    void connection.online
    const wanted = who?.id ?? ''
    void ask<typeof activity>('GET', `/admin/activity?user=${wanted}`).then((result) => { if (wanted === (who?.id ?? '')) activity = result ?? activity })
  })

  const counts = $derived.by(() => {
    const days = new Map<string, number>()
    for (const [at, what, count] of activity ?? []) {
      if (kind !== 'all' && what !== kind) continue
      const day = localDate(at)
      days.set(day, (days.get(day) ?? 0) + count)
    }
    return days
  })

  const many = (count: number, one: string, more = `${one}s`) => `${count.toLocaleString()} ${count === 1 ? one : more}`
  const when = (at: number) => ago(at, Date.now(), store.today)

  const checks = $derived(statistics && jobs && options
    ? checkHealth({ ...statistics, ...jobs, options, problems: store.server.problems, address: location.href, now: Date.now(), ago: when }) : [])
</script>

{#if count && server && ready}
  {#if checks.length}<Health {checks} />{/if}
  <dl class="tiles">
    <div><dt><Icon name="done" size={16} />Completed today</dt><dd>{count.completed_today.toLocaleString()}</dd><dd class="note">{count.completed_week.toLocaleString()} in the last 7 days</dd></div>
    <div><dt><Icon name="list" size={16} />Open tasks</dt><dd>{count.open.toLocaleString()}</dd><dd class="note">{count.added_today.toLocaleString()} added today</dd></div>
    <div><dt><Icon name="trophy" size={16} />All tasks</dt><dd>{count.tasks.toLocaleString()}</dd><dd class="note">Completed {many(count.completed, 'time')} in total</dd></div>
    <div><dt><Icon name="users" size={16} />People</dt><dd>{count.users.toLocaleString()}</dd><dd class="note">{count.active_today} active today, {count.active_week} this week</dd></div>
  </dl>

  {#if Date.now() - statistics!.at > 60_000}<p class="small muted counted">Counted {when(statistics!.at)}, as that takes a while here.</p>{/if}

  <section>
    <div class="row head">
      <h2 class="grow">Activity</h2>
      <select class="field" aria-label="What to count" bind:value={kind}>
        <option value="all">Everything</option>
        {#each Object.entries(KINDS) as [value, name] (value)}<option {value}>{name}</option>{/each}
      </select>
      <PersonPicker label="Whose activity" bind:value={who} />
    </div>
    <Heatmap {counts} title="Activity per day" unit={kind === 'all' ? 'changes' : kind} />
  </section>

  <section>
    <h2>This server</h2>
    <dl class="facts">
      <div><dt>Version</dt><dd>{server.version}</dd></div>
      <div><dt>Running since</dt><dd>{when(server.started_at)}</dd></div>
      <div><dt>Database</dt><dd>{server.database}</dd></div>
      <div><dt>Signing in</dt><dd>{[server.password_login && 'Password', server.sso && `Single sign-on (${server.sso})`].filter(Boolean).join(', ')}</dd></div>
      <div><dt>Projects</dt><dd>{count.projects.toLocaleString()}, {count.shared.toLocaleString()} shared</dd></div>
      <div><dt>Comments</dt><dd>{count.comments.toLocaleString()}</dd></div>
      <div><dt>In the trash</dt><dd>{many(count.trash, 'task')}</dd></div>
      <div><dt>Guest links</dt><dd>{count.guest_links.toLocaleString()} working</dd></div>
      <div><dt>API keys</dt><dd>{count.api_keys.toLocaleString()}</dd></div>
      <div><dt>Webhooks</dt><dd>{server.webhooks ? `${count.webhooks.toLocaleString()} on, ${many(count.waiting_deliveries, 'event')} waiting` : 'Turned off'}</dd></div>
    </dl>
  </section>
{:else}<Loading {failed} retry={() => Promise.all([loadCounts(), load()])} />{/if}

<style>
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(165px, 1fr)); gap: 22px 28px; margin: 4px 0 34px; }
  .tiles dt { display: flex; align-items: center; gap: 6px; font-size: 13.5px; color: var(--muted); }
  .tiles dd { margin: 0; font-size: 34px; font-weight: 650; line-height: 1.25; letter-spacing: -0.02em; }
  .tiles .note { font-weight: 400; line-height: inherit; letter-spacing: 0; font-size: 13px; color: var(--muted); }
  .counted { margin: -20px 0 26px; }
  section { margin-bottom: 38px; }
  h2 { font-size: 17px; }
  .head h2 { flex: 1 0 auto; }
  .head { flex-wrap: wrap; margin-bottom: 14px; }
  .head .field, .head :global(.picker-btn) { width: auto; max-width: 240px; padding: 5px 8px; font-size: 14px; }
  .facts { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 0 36px; margin: 8px 0 0; }
  .facts div { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; border-bottom: 1px solid var(--line-soft); font-size: 14.5px; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; text-align: right; overflow-wrap: anywhere; }
</style>
