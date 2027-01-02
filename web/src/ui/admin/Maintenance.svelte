<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, formatBytes, type Backup, type Job, type Options, type ShownOptions } from '../../lib/admin'
  import { formatMoment } from '../../lib/dates'
  import { store } from '../../lib/store.svelte'
  import { synchronize } from '../../lib/sync.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import Modal from '../Modal.svelte'
  import Icon, { type IconName } from '../Icon.svelte'
  import Email from './Email.svelte'
  import Loading from '../Loading.svelte'
  import RestoreBackup from './RestoreBackup.svelte'

  const ABOUT: Record<Job['name'], { icon: IconName; title: string; text: string }> = {
    'clean-up': { icon: 'trash', title: 'Clean up', text: 'Removes what isn’t kept any longer: old trash and activity, expired sessions and invites, demo accounts that ended, and pictures for link previews.' },
    backup: { icon: 'archive', title: 'Back up', text: 'Saves a copy of the whole database on the server.' },
    optimize: { icon: 'streak', title: 'Optimize the database', text: 'Frees space and makes it faster. Others have to wait while this runs, usually a few seconds.' },
    webhooks: { icon: 'link', title: 'Send waiting webhooks', text: 'Retries the events that a service didn’t accept earlier.' },
    sync: { icon: 'repeat', title: 'Sync all accounts', text: 'Looks for changes in other apps and Wobbo servers now, for everyone who syncs with them. That happens by itself too, but less often after a problem.' },
  }
  let shown = $state.raw<ShownOptions>()
  let failed = $state(false)
  const options = $derived(shown?.options)
  let data = $state.raw<{ jobs: Job[]; backups: Backup[]; before_restore: Backup[] }>()
  let restoring = $state.raw<Backup>()
  let message = $state('')
  /** Whether the dialog to close the server, or to change what others see, is open. */
  let editing = $state(false)
  let busy = $state(false)

  const loadOptions = () => ask<ShownOptions>('GET', '/admin/options').then((result) => {
    shown = result
    failed = !result
  })
  void loadOptions()
  function edit() {
    message = shown!.options.maintenance_message
    editing = true
  }
  const load = async () => { data = (await ask<NonNullable<typeof data>>('GET', '/admin/jobs')) ?? data }
  void load()
  // See when they are done.
  $effect(() => {
    if (!data?.jobs.some(({ running }) => running)) return
    // Goes on when it can't be asked for a moment.
    const timer = setInterval(load, 700)
    return () => clearInterval(timer)
  })

  async function save(input: Record<string, unknown>) {
    const result = await ask<ShownOptions>('PATCH', '/admin/options', input)
    if (result) shown = result
    return !!result
  }
  async function change(input: Record<string, unknown>, done: string) {
    busy = true
    if (await save(input)) {
      editing = false
      toast(done)
      void synchronize()
    }
    busy = false
  }
  function submit(event: SubmitEvent) {
    event.preventDefault()
    void change({ maintenance: true, maintenance_message: message }, options!.maintenance ? 'Message saved' : 'The server is closed')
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
    if (!last) return 'Hasn’t run yet'
    const when = ago(last.started_at, Date.now(), store.today)
    if (!last.finished_at) return `Stopped halfway, ${when}`
    return `${last.failed ? 'Failed: ' : ''}${last.message}, ${when}`
  }
</script>

{#snippet row(job: Job)}
  <li>
    <Icon name={ABOUT[job.name].icon} size={20} />
    <div class="grow">
      <strong>{ABOUT[job.name].title}</strong>{#if job.every_days}<span class="muted small often">{often[job.every_days] ?? `Every ${job.every_days} days`}</span>{/if}
      <p class="muted small">{job.available ? ABOUT[job.name].text : job.name === 'sync' ? 'Syncing with other apps is turned off in the settings.' : 'This doesn’t work with a database in memory.'}</p>
      {#if job.available}<p class={['small', { waits: true, failed: job.last?.failed && !job.running }]} aria-busy={job.running} role="status">{status(job)}</p>{/if}
    </div>
    {#if job.available}<button type="button" class="btn" disabled={job.running} aria-label="Run now: {ABOUT[job.name].title}" onclick={() => start(job.name)}>Run now</button>{/if}
  </li>
{/snippet}
{#snippet saved(backup: Backup, what: string)}
  <li class="saved"><span class="grow">{formatMoment(backup.at)}<br /><span class="muted small">{formatBytes(backup.bytes)}</span></span>
    <button type="button" class="btn" aria-label="Restore the {what} of {formatMoment(backup.at)}" onclick={() => (restoring = backup)}>Restore…</button>
    <a class="btn" href="/api/admin/backups/{backup.name}" download={backup.name} aria-label="Download the {what} of {formatMoment(backup.at)}"><Icon name="download" size={16} /><span class="word">Download</span></a></li>
{/snippet}
{#snippet mode(options: Options)}
  <section class={['mode', { on: options.maintenance }]}>
    <div class="grow">
      <h2><Icon name="lock" />Maintenance mode</h2>
      {#if options.maintenance}
        <p><strong>The server is closed.</strong> Only administrators can sign in, and only these pages can change something.</p>
        {#if options.maintenance_message}<p class="message">“{options.maintenance_message}”</p>{/if}
      {:else}<p class="muted small">Close the server for everyone but administrators, for example during an upgrade.</p>{/if}
    </div>
    {#if options.maintenance}
      <div class="row buttons">
        <button type="button" class="btn" onclick={edit}>Change message</button>
        <button type="button" class="btn primary" disabled={busy} onclick={() => change({ maintenance: false }, 'The server is open again')}>Open the server</button>
      </div>
    {:else}<button type="button" class="btn" onclick={edit}>Close the server…</button>{/if}
  </section>
{/snippet}

{#if options}
  {#if options.maintenance}{@render mode(options)}{/if}
  {#if editing}
    <Modal title={options.maintenance ? 'Message during maintenance' : 'Close the server'} onclose={() => (editing = false)}>
      <form onsubmit={submit}>
        {#if !options.maintenance}<p>Only administrators can still sign in, to these pages. Apps keep what people change in the meantime, and save it once the server opens again. Webhooks wait too.</p>{/if}
        <label class="stack">Message for everyone else
          <textarea class="field" data-autofocus rows="3" maxlength="500" placeholder="This server is being worked on. It will be back soon." bind:value={message}></textarea></label>
        {#if !options.maintenance}<p class="muted small">Locked out? Run <code>wobbo maintenance off</code> on the server.</p>{/if}
        <div class="row buttons">
          <button class="btn primary" disabled={busy}>{options.maintenance ? 'Save' : 'Close the server'}</button>
          <button type="button" class="btn" onclick={() => (editing = false)}>Cancel</button>
        </div>
      </form>
    </Modal>
  {/if}

  {#if data?.jobs.some(({ name, available }) => name === 'backup' && available)}
    <section>
      <h2><Icon name="archive" />Backups</h2>
      <p class="muted small">They stay on this server, so also keep a copy somewhere else. A backup has everything of everyone in it, and downloads are noted in the audit log.</p>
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
        {#each data.jobs.filter(({ name }) => name === 'backup') as job (job.name)}{@render row(job)}{/each}
        {#each data.backups as backup (backup.name)}{@render saved(backup, 'backup')}
        {:else}<li class="muted">There are none yet.</li>{/each}
      </ul>
      {#if data.before_restore.length}
        <h3>Made before restoring</h3>
        <p class="muted small">The state of the server right before each restore, to go back to that moment. These aren’t deleted automatically, only by hand on the server.</p>
        <ul>{#each data.before_restore as backup (backup.name)}{@render saved(backup, 'copy')}{/each}</ul>
      {/if}
    </section>
  {/if}
  {#if restoring}<RestoreBackup backup={restoring} onclose={(restored) => { restoring = undefined; if (restored) void Promise.all([loadOptions(), load()]) }} />{/if}
  <Email />

  <section>
    <h2><Icon name="repeat" />Jobs</h2>
    <ul>
      {#each data?.jobs ?? [] as job (job.name)}
        {#if !(job.name === 'backup' && job.available)}{@render row(job)}{/if}
      {/each}
    </ul>
  </section>
  {#if !options.maintenance}{@render mode(options)}{/if}
{:else}<Loading {failed} retry={() => Promise.all([loadOptions(), load()])} />{/if}

<style>
  section { max-width: 720px; margin-bottom: 36px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  .mode { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; }
  .mode > .grow { flex: 1 1 300px; }
  .mode.on { padding: 16px 18px; border: 1px solid var(--soon); border-radius: 14px; background: color-mix(in srgb, var(--soon) 9%, var(--bg)); }
  .message { margin-top: 6px; white-space: pre-wrap; overflow-wrap: anywhere; }
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  .buttons { gap: 8px; }
  textarea { resize: vertical; }
  li { display: flex; align-items: center; gap: 14px; padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  li > :global(svg) { flex: none; color: var(--muted); }
  .often { margin-left: 8px; }
  h3 { margin-top: 18px; font-size: 15px; }
  .saved { gap: 8px; }
  @media (max-width: 480px) { .word { display: none; } }
  .failed { color: var(--danger); }
  .btn { flex: none; }
  .settings { flex-wrap: wrap; gap: 16px; margin: 14px 0 6px; align-items: end; }
  .settings label { flex: 0 1 180px; min-width: 0; }
</style>
