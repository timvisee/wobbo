<script lang="ts">
  // What is good to decide first on a new server. All of it is also on the pages
  // for administrators, so nothing is lost by leaving.
  import { ago } from '../lib/activity'
  import { ask, type Backup, type Job, type Options, type ShownOptions } from '../lib/admin'
  import { checkHealth, type Count, type ServerInfo } from '../lib/health'
  import { ACCENTS } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import { announce } from '../lib/toasts.svelte'
  import { finishStep } from '../ui/GettingStarted.svelte'
  import Health from '../ui/admin/Health.svelte'
  import Icon from '../ui/Icon.svelte'
  import Invites from '../ui/Invites.svelte'
  import Loading from '../ui/Loading.svelte'
  import Mascot from '../ui/Mascot.svelte'
  import Modal from '../ui/Modal.svelte'

  let options = $state.raw<Options>()
  let statistics = $state.raw<{ counts: Record<Count, number>; server: ServerInfo }>()
  let jobs = $state.raw<{ jobs: Job[]; backups: Backup[] }>()
  let failed = $state(false)
  async function load() {
    failed = false
    const [shown, counted, work] = await Promise.all([
      ask<ShownOptions>('GET', '/admin/options'),
      ask<typeof statistics>('GET', `/admin/statistics?today=${new Date(`${store.today}T00:00`).getTime()}`),
      ask<typeof jobs>('GET', '/admin/jobs'),
    ])
    options = shown?.options
    statistics = counted
    jobs = work
    failed = !options
  }
  void load()

  async function save(change: Partial<Options>) {
    const before = options
    options = { ...options!, ...change }
    const result = await ask<ShownOptions>('PATCH', '/admin/options', change)
    // What is on screen is what counts.
    options = result?.options ?? before
    if (result) announce('Saved')
  }

  /** Only what takes some work outside of the app. */
  const ABOUT = ['Connection', 'Address', 'Email', 'Backups', 'Storage']
  const checks = $derived(statistics && jobs && options
    ? checkHealth({ ...statistics, ...jobs, options, address: location.href, now: Date.now(), ago: (at) => ago(at, Date.now(), store.today) }).filter(({ name }) => ABOUT.includes(name)) : [])

  let inviting = $state(false)
  let adding = $state(true)
</script>

<div class="page">
  <header><h1>Set up your server</h1></header>
  <div class="intro">
    <Mascot mood="hello" size={92} />
    <p><strong>Welcome, {store.user?.name}! I’m Wobbo.</strong> You’re the administrator here. These are good to look at first, and all of them have a sensible start. Changes are saved right away.</p>
  </div>
  {#if options}
    <section>
      <h2><Icon name="edit" />Name and look</h2>
      <label class="setting">
        <span><strong>Name</strong><span class="muted small">For the sign-in page and the title of the window, such as the name of your home or team</span></span>
        <input class="field" maxlength="60" required value={options.name} onchange={async (event) => { const input = event.currentTarget; if (input.reportValidity()) { await save({ name: input.value }); input.value = options!.name } }} />
      </label>
      <div class="setting">
        <div><strong id="setup-theme">Theme</strong><p class="muted small">For everyone who doesn’t choose their own</p></div>
        <div class="choices" role="radiogroup" aria-labelledby="setup-theme">
          {#each [['system', 'Automatic'], ['light', 'Light'], ['dark', 'Dark']] as const as [value, title] (value)}
            <label><input type="radio" name="setup-theme" checked={options.theme === value} onchange={() => save({ theme: value })} />{title}</label>
          {/each}
        </div>
      </div>
      <div class="setting">
        <div><strong id="setup-accent">Color</strong><p class="muted small">What people start with, until they pick one</p></div>
        <div class="colors" role="radiogroup" aria-labelledby="setup-accent">
          {#each Object.entries(ACCENTS) as [value, title] (value)}
            <label {title} data-accent={value}><input type="radio" name="setup-accent" aria-label={title} checked={options.accent === value} onchange={() => save({ accent: value })} /><Icon name="check" size={16} /></label>
          {/each}
        </div>
      </div>
    </section>
    <section>
      <h2><Icon name="users" />Who can join</h2>
      <div class="ways" role="radiogroup" aria-label="Who can join">
        <label><input type="radio" name="setup-join" checked={!options.open_signup} onchange={() => save({ open_signup: false })} /><span><strong>People you invite</strong><span class="muted small">They need a link from you to create an account</span></span></label>
        <label><input type="radio" name="setup-join" checked={options.open_signup} onchange={() => save({ open_signup: true })} /><span><strong>Anyone</strong><span class="muted small">Everyone who can reach this server can create an account</span></span></label>
      </div>
      <button type="button" class="btn" onclick={() => (inviting = adding = true)}><Icon name="plus" size={16} />Invite someone</button>
    </section>
    {#if checks.length}
      <section>
        <Health {checks} />
        <p class="muted small">You can always find this in the menu under your name, at <a href="/admin">Administration</a>. The <a href="https://github.com/timvisee/wobbo/blob/master/docs/server.md" target="_blank" rel="noopener noreferrer">documentation</a> explains how to set up HTTPS and email.</p>
      </section>
    {/if}
    <footer><a class="btn primary" href="/today" onclick={() => finishStep('setup')}>Go to my tasks</a></footer>
  {:else}<Loading {failed} retry={load} />{/if}
</div>
{#if inviting}
  <Modal title="Invite someone" onclose={() => (inviting = false)}>
    <div class="invites"><Invites path="/invites" bind:adding oncancel={() => (inviting = false)} /></div>
  </Modal>
{/if}

<style>
  .invites { padding: 10px 18px 18px; }
  .intro { display: flex; align-items: center; gap: 18px; max-width: 680px; margin-bottom: 26px; }
  section, footer { max-width: 720px; margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; margin-bottom: 3px; font-size: 17px; }
  h2 :global(svg) { color: var(--accent); }
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 10px 24px; min-height: 58px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  strong { display: block; font-weight: 500; }
  .field { flex: none; width: 230px; }
  .choices { display: flex; padding: 3px; border-radius: 9px; background: var(--bg-hover); }
  .choices label { padding: 5px 13px; border-radius: 7px; font-size: 14px; cursor: pointer; }
  .choices label:has(:checked) { background: var(--bg-chosen); font-weight: 600; box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  .choices input, .colors input { position: absolute; opacity: 0; pointer-events: none; }
  .choices label:has(:focus-visible), .colors label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .colors { display: flex; flex-wrap: wrap; gap: 9px; }
  .colors label { position: relative; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: var(--accent); color: transparent; cursor: pointer; }
  .colors label:has(:checked) { color: var(--on-accent); }
  .ways { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin: 10px 0 14px; }
  .ways label { display: flex; align-items: flex-start; gap: 10px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 11px; cursor: pointer; }
  .ways label:has(:checked) { border-color: var(--accent); background: var(--accent-soft); }
  .ways input { flex: none; width: 17px; height: 17px; margin: 3px 0 0; accent-color: var(--accent); }
  @media (max-width: 760px) {
    .setting { flex-direction: column; align-items: stretch; }
    .setting .choices { align-self: flex-start; }
    .field { width: 100%; }
    .colors label { width: 38px; height: 38px; }
    .ways { grid-template-columns: 1fr; }
  }
</style>
