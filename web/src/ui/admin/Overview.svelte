<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, formatBytes, type Backup, type Job, type Options, type ShownOptions } from '../../lib/admin'
  import { localDate } from '../../lib/dates'
  import { store } from '../../lib/store.svelte'
  import { DEFAULT_KIND, KINDS, type Kind } from './kinds'
  import Heatmap from '../Heatmap.svelte'
  import PersonPicker from './PersonPicker.svelte'
  import type { Person } from './shared.svelte'
  import Icon, { type IconName } from '../Icon.svelte'
  import Loading from '../Loading.svelte'

  /** From here on, a real database server is worth the effort. */
  const MANY = 1000

  type Count = 'users' | 'active_week' | 'active_today' | 'admins' | 'projects' | 'shared' | 'tasks' | 'open' | 'added_today' | 'completed_today' | 'completed_week' | 'completed' | 'comments' | 'trash' | 'guest_links' | 'api_keys' | 'webhooks' | 'broken_webhooks' | 'waiting_deliveries'
  interface Statistics {
    /** Not this moment, if they take long to count. */
    at: number
    counts: Record<Count, number>
    server: { version: string; started_at: number; database: string; database_bytes: number; public_url: string; password_login: boolean; sso: string | null; webhooks: boolean }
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

  $effect(() => {
    const midnight = new Date(`${store.today}T00:00`).getTime()
    void ask<Statistics>('GET', `/admin/statistics?today=${midnight}`).then((result) => { statistics = result ?? statistics; failed = !statistics })
  })
  void ask<typeof jobs>('GET', '/admin/jobs').then((result) => (jobs = result))
  void ask<ShownOptions>('GET', '/admin/options').then((result) => (options = result?.options))
  $effect(() => {
    const wanted = who?.id ?? ''
    void ask<typeof activity>('GET', `/admin/activity?user=${wanted}`).then((result) => { if (wanted === (who?.id ?? '')) activity = result })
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

  /** Things that an administrator would want to know about. */
  const concerns = $derived.by(() => {
    if (!statistics || !jobs || !options) return []
    const { server, counts } = statistics
    const found: { icon: IconName; text: string; path?: string; link?: string }[] = []
    if (options.maintenance) found.push({ icon: 'lock', text: 'The server is closed for maintenance.', path: '/admin/maintenance', link: 'Open it again' })
    if (!server.public_url.startsWith('https:') && !/^http:\/\/(localhost|127\.)/.test(server.public_url)) found.push({ icon: 'lock', text: 'Connections aren’t encrypted, so others on the network could read passwords and tasks. Put a reverse proxy with HTTPS in front.' })
    for (const { name, last } of jobs.jobs) if (last?.failed) found.push({ icon: 'offline', text: `The last ${name} failed: ${last.message}`, path: '/admin/maintenance', link: 'Have a look' })
    const canBackUp = jobs.jobs.some((job) => job.name === 'backup' && job.available)
    if (canBackUp && !options.backup_days) found.push({ icon: 'archive', text: 'Automatic backups are turned off.', path: '/admin/maintenance', link: 'Turn them on' })
    if (server.database === 'SQLite' && counts.users > MANY) found.push({ icon: 'users', text: `SQLite does one thing at a time, which can get slow with ${counts.users.toLocaleString()} people. PostgreSQL is a better fit for this many.` })
    if (counts.broken_webhooks) found.push({ icon: 'link', text: `${many(counts.broken_webhooks, 'webhook')} stopped because of problems. Whoever made ${counts.broken_webhooks === 1 ? 'it' : 'them'} can see why.` })
    if (counts.admins === 1 && counts.users > 1) found.push({ icon: 'shield', text: 'You are the only administrator. With a second one, someone can still get in if you can’t.', path: '/admin/people', link: 'People' })
    if (options.open_signup) found.push({ icon: 'users', text: 'Anyone who can reach this server can create an account.', path: '/admin/settings', link: 'Change this' })
    return found
  })
</script>

{#if count && server}
  <dl class="tiles">
    <div><dt><Icon name="done" size={16} />Completed today</dt><dd>{count.completed_today.toLocaleString()}</dd><p>{count.completed_week.toLocaleString()} in the last 7 days</p></div>
    <div><dt><Icon name="list" size={16} />Open tasks</dt><dd>{count.open.toLocaleString()}</dd><p>{count.added_today.toLocaleString()} added today</p></div>
    <div><dt><Icon name="trophy" size={16} />All tasks</dt><dd>{count.tasks.toLocaleString()}</dd><p>Completed {many(count.completed, 'time')} in total</p></div>
    <div><dt><Icon name="users" size={16} />People</dt><dd>{count.users.toLocaleString()}</dd><p>{count.active_today} active today, {count.active_week} this week</p></div>
  </dl>

  {#if Date.now() - statistics!.at > 60_000}<p class="small muted counted">Counted {when(statistics!.at)}, as that takes a while here.</p>{/if}

  {#if concerns.length}
    <section>
      <h2>Worth a look</h2>
      <ul class="concerns">
        {#each concerns as { icon, text, path, link } (text)}
          <li><Icon name={icon} size={18} /><span class="grow">{text}</span>{#if path}<a href={path}>{link}</a>{/if}</li>
        {/each}
      </ul>
    </section>
  {/if}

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
      <div><dt>Address</dt><dd>{server.public_url}</dd></div>
      <div><dt>Database</dt><dd>{server.database}, {formatBytes(server.database_bytes)}</dd></div>
      <div><dt>Signing in</dt><dd>{[server.password_login && 'Password', server.sso && `Single sign-on (${server.sso})`].filter(Boolean).join(', ')}</dd></div>
      <div><dt>Projects</dt><dd>{count.projects.toLocaleString()}, {count.shared.toLocaleString()} shared</dd></div>
      <div><dt>Comments</dt><dd>{count.comments.toLocaleString()}</dd></div>
      <div><dt>In the trash</dt><dd>{many(count.trash, 'task')}</dd></div>
      <div><dt>Guest links</dt><dd>{count.guest_links.toLocaleString()} working</dd></div>
      <div><dt>API keys</dt><dd>{count.api_keys.toLocaleString()}</dd></div>
      <div><dt>Webhooks</dt><dd>{server.webhooks ? `${count.webhooks.toLocaleString()} on, ${many(count.waiting_deliveries, 'event')} waiting` : 'Turned off'}</dd></div>
      {#if jobs?.backups.length}<div><dt>Last backup</dt><dd>{when(jobs.backups[0].at)}</dd></div>{/if}
    </dl>
  </section>
{:else}<Loading {failed} retry={() => location.reload()} />{/if}

<style>
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(165px, 1fr)); gap: 22px 28px; margin: 4px 0 34px; }
  .tiles dt { display: flex; align-items: center; gap: 6px; font-size: 13.5px; color: var(--muted); }
  .tiles dd { margin: 0; font-size: 34px; font-weight: 650; line-height: 1.25; letter-spacing: -0.02em; }
  .tiles p { font-size: 13px; color: var(--muted); }
  .counted { margin: -20px 0 26px; }
  section { margin-bottom: 38px; }
  h2 { font-size: 17px; }
  .head h2 { flex: 1 0 auto; }
  .concerns { margin-top: 8px; border: 1px solid var(--line); border-radius: 12px; }
  .concerns li { display: flex; align-items: center; gap: 12px; padding: 11px 14px; }
  .concerns li + li { border-top: 1px solid var(--line-soft); }
  .concerns :global(svg) { flex: none; color: var(--soon); }
  .concerns a { flex: none; color: var(--accent); font-weight: 600; }
  .head { flex-wrap: wrap; margin-bottom: 14px; }
  .head .field, .head :global(.picker-btn) { width: auto; max-width: 240px; padding: 5px 8px; font-size: 14px; }
  .facts { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 0 36px; margin: 8px 0 0; }
  .facts div { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; border-bottom: 1px solid var(--line-soft); font-size: 14.5px; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; text-align: right; overflow-wrap: anywhere; }
  @media (max-width: 760px) { .concerns li { flex-wrap: wrap; } .concerns .grow { flex-basis: 70%; } .concerns a { margin-left: 30px; } }
</style>
