<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, formatBytes, type Backup, type Job, type ShownOptions } from '../../lib/admin'
  import { formatMoment } from '../../lib/dates'
  import { store } from '../../lib/store.svelte'
  import { synchronize } from '../../lib/sync.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import Icon, { type IconName } from '../Icon.svelte'

  const ABOUT: Record<Job['name'], { icon: IconName; title: string; text: string }> = {
    'clean-up': { icon: 'trash', title: 'Clean up', text: 'Removes what is past its time: the trash, old activity, and expired sessions and invites.' },
    backup: { icon: 'archive', title: 'Back up', text: 'Saves a copy of the whole database on the server.' },
    optimize: { icon: 'streak', title: 'Optimize the database', text: 'Frees space and makes it faster. Others have to wait while this runs, mostly a few seconds.' },
    webhooks: { icon: 'link', title: 'Send waiting webhooks', text: 'Tries events again now that a service didn’t accept earlier.' },
  }
  let shown = $state.raw<ShownOptions>()
  const options = $derived(shown?.options)
  let data = $state.raw<{ jobs: Job[]; backups: Backup[] }>()
  let message = $state('')
  let busy = $state(false)

  void ask<ShownOptions>('GET', '/admin/options').then((result) => {
    shown = result
    message = result?.options.maintenance_message ?? ''
  })
  const load = async () => { data = (await ask<NonNullable<typeof data>>('GET', '/admin/jobs')) ?? data }
  void load()
  // See when they are done.
  $effect(() => {
    if (!data?.jobs.some(({ running }) => running)) return
    const timer = setTimeout(load, 700)
    return () => clearTimeout(timer)
  })

  async function save(input: Record<string, unknown>) {
    const result = await ask<ShownOptions>('PATCH', '/admin/options', input)
    if (result) shown = result
    return !!result
  }
  async function toggle() {
    const on = !shown!.options.maintenance
    busy = true
    if (await save({ maintenance: on, maintenance_message: message })) {
      toast(on ? 'The server is closed' : 'The server is open again')
      void synchronize()
    }
    busy = false
  }
  async function start(name: Job['name']) {
    await ask('POST', `/admin/jobs/${name}`)
    await load()
  }
  async function saveNumber(key: 'backup_days' | 'keep_backups', input: HTMLInputElement | HTMLSelectElement) {
    if (input.reportValidity() && (await save({ [key]: Number(input.value) }))) {
      toast('Saved')
      await load()
    } else input.value = `${shown!.options[key]}`
  }
  const often = $derived({ 0: 'Never', 1: 'Every day', 7: 'Every week', 30: 'Every 30 days' } as Record<number, string>)
  const status = ({ running, last }: Job) => {
    if (running) return 'Running…'
    if (!last) return 'Didn’t run yet'
    const when = ago(last.started_at, Date.now(), store.today)
    if (!last.finished_at) return `Stopped halfway, ${when}`
    return `${last.failed ? 'Failed: ' : ''}${last.message}, ${when}`
  }
</script>

{#if options}
  <section class={['mode', { on: options.maintenance }]}>
    <h2><Icon name="lock" />Maintenance mode</h2>
    <p>{#if options.maintenance}<strong>The server is closed.</strong> Only administrators can sign in, and only these pages can change something.
      {:else}Close the server for everyone but administrators, for example during an upgrade. Apps keep what people change in the meantime, and save it once the server opens again. Webhooks wait too.{/if}</p>
    <label class="stack">Message for everyone else
      <textarea class="field" rows="2" maxlength="500" placeholder="This server is being worked on. It will be back soon." bind:value={message} onchange={() => options.maintenance && save({ maintenance_message: message })}></textarea></label>
    <button type="button" class={['btn', { primary: options.maintenance }]} disabled={busy} onclick={toggle}>{options.maintenance ? 'Open the server' : 'Close the server'}</button>
    <p class="muted small">Locked out? Run <code>wobbo maintenance off</code> on the server.</p>
  </section>

  <section>
    <h2><Icon name="repeat" />Jobs</h2>
    <ul>
      {#each data?.jobs ?? [] as job (job.name)}
        <li>
          <Icon name={ABOUT[job.name].icon} size={20} />
          <div class="grow">
            <strong>{ABOUT[job.name].title}</strong>{#if job.every_days}<span class="muted small often">{often[job.every_days] ?? `Every ${job.every_days} days`}</span>{/if}
            <p class="muted small">{job.available ? ABOUT[job.name].text : 'PostgreSQL has its own tool for this, pg_dump.'}</p>
            {#if job.available}<p class={['small', { failed: job.last?.failed && !job.running }]} role="status">{status(job)}</p>{/if}
          </div>
          {#if job.available}<button type="button" class="btn" disabled={job.running} aria-label="Run {ABOUT[job.name].title}" onclick={() => start(job.name)}>Run now</button>{/if}
        </li>
      {/each}
    </ul>
  </section>

  {#if data?.jobs.some(({ name, available }) => name === 'backup' && available)}
    <section>
      <h2><Icon name="archive" />Backups</h2>
      <p class="muted small">They stay on this server, so also keep a copy somewhere else. A backup has everything of everyone in it, and downloads are noted in the log.</p>
      <div class="row settings">
        <label class="stack">Make one automatically
          <select class="field" value={options.backup_days} onchange={(event) => saveNumber('backup_days', event.currentTarget)}>
            {#each Object.entries(often) as [days, name] (days)}<option value={Number(days)}>{name}</option>{/each}
            {#if !(options.backup_days in often)}<option value={options.backup_days}>Every {options.backup_days} days</option>{/if}
          </select></label>
        <label class="stack">Number to keep
          <input class="field" type="number" min="1" max="365" required value={options.keep_backups} onchange={(event) => saveNumber('keep_backups', event.currentTarget)} /></label>
      </div>
      <ul>
        {#each data.backups as { name, bytes, at } (name)}
          <li><span class="grow">{formatMoment(at)}<br /><span class="muted small">{formatBytes(bytes)}</span></span>
            <a class="btn" href="/api/admin/backups/{name}" download={name} aria-label="Download the backup of {formatMoment(at)}"><Icon name="download" size={16} />Download</a></li>
        {:else}<li class="muted">There are none yet.</li>{/each}
      </ul>
    </section>
  {/if}
{/if}

<style>
  section { max-width: 720px; margin-bottom: 36px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  .mode { display: grid; justify-items: start; gap: 12px; padding: 18px 20px; border: 1px solid var(--line); border-radius: 14px; }
  .mode.on { border-color: var(--soon); background: color-mix(in srgb, var(--soon) 9%, var(--bg)); }
  .mode .stack { width: 100%; }
  textarea { resize: vertical; }
  li { display: flex; align-items: center; gap: 14px; padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  li > :global(svg) { flex: none; color: var(--muted); }
  .often { margin-left: 8px; }
  .failed { color: var(--danger); }
  .btn { flex: none; }
  .settings { gap: 16px; margin: 14px 0 6px; align-items: end; }
  .settings .field { width: 180px; }
</style>
