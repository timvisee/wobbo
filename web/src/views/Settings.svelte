<script lang="ts">
  import { givesFocusBack } from '../lib/focus'
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { DAY_NAMES, formatTime } from '../lib/dates'
  import { appChoice, onAndroid } from '../lib/app-link.svelte'
  import { askFirst } from '../lib/question.svelte'
  import { settings, updateSettings, uses, type Settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { showHeading, showTab, TABS } from '../lib/tabs'
  import { chooseTheme, theme, type Theme } from '../lib/theme.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import type { AuthInfo } from '../lib/types'
  import AccentPicker from '../ui/AccentPicker.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import About from '../ui/About.svelte'
  import ApiKeys from '../ui/ApiKeys.svelte'
  import CopyLink from '../ui/CopyLink.svelte'
  import DeleteAccount from '../ui/DeleteAccount.svelte'
  import Features from '../ui/Features.svelte'
  import Icon from '../ui/Icon.svelte'
  import AccountSync from '../ui/AccountSync.svelte'
  import Import from '../ui/Import.svelte'
  import { usualMode } from '../lib/appearance.svelte'
  import { foldedSections, foldedTasks } from '../lib/folding.svelte'
  import AppearanceSettings from '../ui/AppearanceSettings.svelte'
  import Labels from '../ui/Labels.svelte'
  import Notifications from '../ui/Notifications.svelte'
  import Sessions from '../ui/Sessions.svelte'
  import DemoDevices from '../ui/DemoDevices.svelte'
  import TwoStep from '../ui/TwoStep.svelte'
  import Templates from '../ui/Templates.svelte'
  import WallDisplays from '../ui/WallDisplays.svelte'
  import { letterKeys, lettersWork } from '../lib/shortcuts.svelte'
  import NewPassword from '../ui/NewPassword.svelte'

  let { tab: asked }: { tab: string } = $props()
  /** Others, such as those that only the Android app has, are the first. */
  const tab = $derived(TABS.some(({ path }) => path === `/settings/${asked}`) ? asked : '')

  const user = $derived(store.user!)
  const current = $derived(settings())
  /** Picking a color wouldn't show then. */
  const ownAccent = $derived(!!(current.look?.light?.accent || current.look?.dark?.accent))
  const isCurrent = (path: string) => path === `/settings${tab && `/${tab}`}`

  // Emails lead to this.
  if (location.hash === '#reminders') showHeading('Reminders')

  let auth = $state<AuthInfo>()
  api<AuthInfo>('GET', '/auth').then((result) => (auth = result)).catch(() => {})

  let name = $state(untrack(() => store.user!.name))
  let email = $state(untrack(() => store.user!.email))
  // It can change elsewhere, such as by opening the link to confirm it.
  let known = untrack(() => store.user!.email)
  $effect(() => {
    if (user.email !== known && untrack(() => email) === known) email = user.email
    known = user.email
  })
  let emailPassword = $state('')
  let currentPassword = $state('')
  let password = $state('')
  let revokeKeys = $state(false)
  let newPassword = $state<NewPassword>()
  /** Who has no password yet comes back here after signing in again. */
  let changingPassword = $state(location.hash === '#password' && !untrack(() => store.user!.has_password))
  if (location.hash === '#password') history.replaceState(history.state, '', location.pathname)
  /** Without a password, the provider has to say that it's really them. */
  async function startPassword() {
    if (user.has_password || !user.has_sso || !auth?.sso) return void (changingPassword = true)
    const started = await request<{ url: string }>('POST', '/me/sso/confirm')
    if (started) location.assign(started.url)
  }
  /** What the server said about these, to show where it was typed. */
  let emailError = $state('')
  let passwordError = $state('')
  /** The new address, which has to be confirmed first. */
  let confirming = $state('')

  async function saveName(event: SubmitEvent) {
    event.preventDefault()
    if (await request('PATCH', '/me', { name })) toast('Name saved')
  }
  async function saveEmail(event: SubmitEvent) {
    event.preventDefault()
    emailError = ''
    const saved = await request<{ confirm: boolean }>('POST', '/me/email', { email, password: emailPassword }, (error) => (emailError = error.message))
    if (!saved) return
    emailPassword = ''
    confirming = saved.confirm ? email : ''
    email = store.user!.email
    if (!saved.confirm) toast('Email address saved')
  }
  async function savePassword(event: SubmitEvent) {
    event.preventDefault()
    if (!newPassword?.check()) return
    passwordError = ''
    if (await request('POST', '/me/password', { current: currentPassword, password, revoke_keys: revokeKeys }, (error) => (passwordError = error.message))) {
      newPassword?.reset()
      stopPassword()
      toast('Password saved, other devices are signed out')
    }
  }
  function stopPassword() {
    changingPassword = revokeKeys = false
    currentPassword = password = passwordError = ''
  }
  /** Asks for the password first, for who has one. */
  let changingSso = $state(false)
  let ssoPassword = $state('')
  let ssoError = $state('')
  function stopSso() {
    changingSso = false
    ssoPassword = ssoError = ''
  }
  async function saveSso(event?: SubmitEvent) {
    event?.preventDefault()
    ssoError = ''
    const refused = (error: Error) => (changingSso ? (ssoError = error.message) : showError(error))
    if (user.has_sso) {
      if (!(await request('DELETE', '/me/sso', { password: ssoPassword }, refused))) return
      stopSso()
      toast('Single sign-on disconnected')
    } else {
      const started = await request<{ url: string }>('POST', '/me/sso', { password: ssoPassword }, refused)
      if (started) location.assign(started.url)
    }
  }
  /** Only known right after creating it. */
  let calendar = $state('')
  async function createCalendar() {
    if (user.has_calendar && !(await askFirst({ title: 'Create a new calendar link?', text: 'Calendars that use the current one stop updating.', button: 'Create new link', danger: true }))) return
    const created = await request<{ path: string }>('POST', '/me/calendar')
    if (created) calendar = location.origin + created.path
  }
  async function deleteCalendar() {
    if (!(await askFirst({ title: 'Remove the calendar link?', text: 'Calendars that use it stop updating.', button: 'Remove calendar link', danger: true }))) return
    if (!(await request('DELETE', '/me/calendar'))) return
    calendar = ''
    toast('Calendar link removed')
  }

  async function download() {
    try {
      const url = URL.createObjectURL(new Blob([JSON.stringify(await api('GET', '/export'), null, 2)], { type: 'application/json' }))
      const link = Object.assign(document.createElement('a'), { href: url, download: `wobbo-${store.today}.json` })
      link.click()
      setTimeout(() => URL.revokeObjectURL(url), 10_000)
    } catch (error) {
      showError(error)
    }
  }
</script>

<div class="page">
  <header><h1>Settings</h1></header>
  <nav class="tabs" aria-label="Settings">
    {#each TABS.filter(({ path, feature }) => !feature || uses(feature) || isCurrent(path)) as { path, title } (path)}
      <a href={path} aria-current={isCurrent(path) ? 'page' : undefined} {@attach showTab(isCurrent(path))}>{title}</a>
    {/each}
  </nav>

  {#if tab === 'account'}
    <section>
      <div class="row"><Avatar id={user.id} name={user.name} size={44} /><div class="grow name"><strong>{user.name}</strong><p class="muted small">{user.email}{user.is_admin ? ', administrator' : ''}</p></div></div>
    </section>
    <section>
      <h2><Icon name="user" />Name</h2>
      <p class="muted">Shown to people you share projects with.</p>
      <form class="inline" onsubmit={saveName}>
        <input class="field" aria-label="Name" required maxlength="100" autocomplete="name" bind:value={name} />
        <button class="btn primary" disabled={!name.trim() || name.trim() === user.name}>Save name</button>
      </form>
    </section>
    {#if user.demo_until}<DemoDevices />{/if}
    {#if auth?.password_login && !user.demo_until}
      {#if user.has_password}
        <section>
          <h2><Icon name="mail" />Email address</h2>
          <p class="muted">You sign in with it, and others use it to share projects with you.</p>
          <form onsubmit={saveEmail} {@attach givesFocusBack}>
            <input class="field" type="email" aria-label="Email address" required autocomplete="email" bind:value={email} />
            {#if email !== user.email}
              <label class="stack">Your password, to confirm<input class="field" type="password" required autocomplete="current-password" aria-describedby={emailError ? 'email-error' : undefined} bind:value={emailPassword} /></label>
            {/if}
            {#if confirming && confirming !== user.email}<p class="small" role="status">Open the link that we sent to <strong>{confirming}</strong> to use that address. Until then, nothing changes.</p>{/if}
            {#if emailError}<p id="email-error" class="error small" role="alert">{emailError}</p>{/if}
            <button class="btn primary" disabled={email === user.email}>Save email address</button>
          </form>
        </section>
      {/if}
      <section>
        <h2><Icon name="lock" />Password</h2>
        {#if changingPassword}
          <p class="muted">Saving a new password signs out your other devices.</p>
          <form onsubmit={savePassword} {@attach givesFocusBack}>
            <input type="text" hidden autocomplete="username" value={user.email} />
            {#if user.has_password}
              <label class="stack">Current password<input class="field" type="password" required autocomplete="current-password" aria-describedby={passwordError ? 'password-error' : undefined} bind:value={currentPassword} {@attach (element) => element.focus()} /></label>
            {/if}
            <NewPassword label="New password" personal={[user.name, user.email]} bind:value={password} bind:this={newPassword} />
            <label class="row small revoke"><input type="checkbox" bind:checked={revokeKeys} />Someone else got in: also remove my API keys, webhooks, ntfy topic, calendar link, wall displays and invites, stop syncing, and turn off my guest links</label>
            {#if passwordError}<p id="password-error" class="error small" role="alert">{passwordError}</p>{/if}
            <div class="row"><button class="btn primary">Save password</button><button type="button" class="btn" onclick={stopPassword}>Cancel</button></div>
          </form>
        {:else}
          <div class="row line">
            <p class="muted grow">{user.has_password ? 'Choose a new one when someone may know it.' : `You don’t have one yet. Choose one to sign in without single sign-on too.${user.has_sso && auth.sso ? ` You sign in at ${auth.sso} again first, to confirm that it’s you.` : ''}`}</p>
            <button type="button" class="btn" onclick={startPassword}>{user.has_password ? 'Change password' : 'Choose a password'}</button>
          </div>
        {/if}
      </section>
      {#if user.has_password}<TwoStep />{/if}
    {/if}
    {#if auth?.sso && !user.demo_until}
      <section>
        <h2><Icon name="key" />Single sign-on</h2>
        {#if changingSso}
          <p class="muted">{user.has_sso ? 'From then on you sign in with your password. You can connect it again.' : `You continue at ${auth.sso} to connect your account.`}</p>
          <form onsubmit={saveSso} {@attach givesFocusBack}>
            <input type="text" hidden autocomplete="username" value={user.email} />
            <label class="stack">Your password, to confirm<input class="field" type="password" required autocomplete="current-password" aria-describedby={ssoError ? 'sso-error' : undefined} bind:value={ssoPassword} {@attach (element) => element.focus()} /></label>
            {#if ssoError}<p id="sso-error" class="error small" role="alert">{ssoError}</p>{/if}
            <div class="row"><button class={['btn', user.has_sso ? 'danger' : 'primary']}>{user.has_sso ? 'Disconnect' : 'Connect'}</button><button type="button" class="btn" onclick={stopSso}>Cancel</button></div>
          </form>
        {:else}
          <div class="row line">
            <p class="muted grow">{user.has_sso ? `Your account is connected to ${auth.sso}.` : `Connect your account to sign in with ${auth.sso}.`}</p>
            {#if !user.has_sso}<button type="button" class="btn" onclick={() => (user.has_password && auth?.password_login ? (changingSso = true) : saveSso())}>Connect {auth.sso}</button>
            {:else if user.has_password && auth.password_login}<button type="button" class="btn" onclick={() => (changingSso = true)}>Disconnect</button>{/if}
          </div>
        {/if}
      </section>
    {/if}
    <Sessions />
    <DeleteAccount />
  {:else if tab === 'labels'}
    <Labels />
  {:else if tab === 'templates'}
    <Templates />
  {:else if tab === 'api'}
    <ApiKeys />
  {:else if tab === 'about'}
    <About />
  {:else if tab === 'data'}
    <section>
      <h2><Icon name="upload" />Import</h2>
      <p class="muted">Bring your tasks along from another app. Choose its backup (ZIP), exported projects or a table (CSV), a calendar file with tasks (ICS), a checklist (Markdown or text), or an export of Wobbo (JSON). Or get everything from your Todoist or Google Tasks account. You choose what to add first, and nothing is added twice when you import again.</p>
      <Import />
    </section>
    <AccountSync />
    <section>
      <h2><Icon name="download" />Export</h2>
      <p class="muted">Download all projects, tasks and comments you have access to, including completed tasks, as a JSON file.</p>
      <button type="button" class="btn" onclick={download}><Icon name="download" size={16} />Download export</button>
    </section>
    <section>
      <h2><Icon name="calendar" />Calendar</h2>
      <p class="muted">Show tasks with a date in your calendar app, by subscribing to a private link. Anyone who has the link can see these tasks.</p>
      {#if calendar}
        <div class="address"><CopyLink link={calendar} /></div>
        <p class="small muted">Copy it now, it won’t be shown again.</p>
      {/if}
      <div class="row buttons">
        <button type="button" class="btn" onclick={createCalendar}>{user.has_calendar ? 'Create a new link' : 'Create link'}</button>
        {#if user.has_calendar}<button type="button" class="btn" onclick={deleteCalendar}>Remove link</button>{/if}
      </div>
    </section>
    <WallDisplays />
  {:else}
    <p class="muted small intro">Changes are saved right away.</p>
    <section>
      <h2><Icon name="palette" />Appearance</h2>
      <div class="setting">
        <div><strong id="theme">Theme</strong><p class="muted small">Only on this device</p></div>
        <div class="choices" role="radiogroup" aria-labelledby="theme">
          {#each [['system', 'Automatic'], ['light', 'Light'], ['dark', 'Dark']] as [value, title] (value)}
            <label><input type="radio" name="theme" checked={theme.value === value} onchange={() => chooseTheme(value as Theme)} />{title}</label>
          {/each}
        </div>
      </div>
      {#if usualMode() === 'light'}
        <label class="setting">
          <span><strong>Dark sidebar</strong><span class="muted small">While the rest is light. A sidebar color of your own under Advanced goes before this.</span></span>
          <input type="checkbox" checked={current.dark_sidebar} onchange={(event) => updateSettings({ dark_sidebar: event.currentTarget.checked })} />
        </label>
      {/if}
      <div class="setting">
        <div><strong id="accent">Color</strong><p class="muted small">{ownAccent ? 'Your own accent under Advanced goes before this one' : 'On all of your devices'}</p></div>
        <AccentPicker labelledby="accent" value={current.accent} onchange={(accent) => updateSettings({ accent })} />
      </div>
      <label class="setting">
        <span><strong>Show the look of projects</strong><span class="muted small">Their backgrounds, headers and emoji. Turn it off for a calmer view, just for you.</span></span>
        <input type="checkbox" checked={current.looks} onchange={(event) => updateSettings({ looks: event.currentTarget.checked })} />
      </label>
      <label class="setting">
        <span><strong>Completed tasks in projects</strong><span class="muted small">Where to show them, once turned on under <em>View</em></span></span>
        <select class="field" value={current.completed_in} onchange={(event) => updateSettings({ completed_in: event.currentTarget.value as Settings['completed_in'] })}>
          <option value="section">In their section</option><option value="below">Below everything</option>
        </select>
      </label>
      <label class="setting">
        <span><strong>Subtasks in lists</strong><span class="muted small">Until you fold or unfold them yourself, which this device remembers</span></span>
        <select class="field" value={current.subtasks} onchange={(event) => { foldedTasks.forget(); updateSettings({ subtasks: event.currentTarget.value as Settings['subtasks'] }) }}>
          <option value="projects">Shown in projects</option><option value="shown">Always shown</option><option value="folded">Folded</option>
        </select>
      </label>
      <label class="setting">
        <span><strong>Sections in lists</strong><span class="muted small">Also until you fold or unfold them yourself</span></span>
        <select class="field" value={current.fold_sections ? 'folded' : 'shown'} onchange={(event) => { foldedSections.forget(); updateSettings({ fold_sections: event.currentTarget.value === 'folded' }) }}>
          <option value="shown">Shown</option><option value="folded">Folded</option>
        </select>
      </label>
      <AppearanceSettings />
    </section>
    <section>
      <h2><Icon name="clock" />Date and time</h2>
      <label class="setting">
        <strong>First day of the week</strong>
        <select class="field" value={String(current.week_start)} onchange={(event) => updateSettings({ week_start: Number(event.currentTarget.value) })}>
          {#each [0, 5, 6] as day (day)}<option value={String(day)}>{DAY_NAMES[day]}</option>{/each}
        </select>
      </label>
      <label class="setting">
        <span><strong>Time format</strong><span class="muted small">Your browser prefers {formatTime('17:30', null)}</span></span>
        <select class="field" value={current.time_format} onchange={(event) => updateSettings({ time_format: event.currentTarget.value as Settings['time_format'] })}>
          <option value="auto">Automatic</option><option value="24">24 hours (17:30)</option><option value="12">12 hours (5:30 PM)</option>
        </select>
      </label>
    </section>
    <section>
      <h2><Icon name="goal" />Planning</h2>
      <label class="setting">
        <strong>Start page</strong>
        <select class="field" value={current.home} onchange={(event) => updateSettings({ home: event.currentTarget.value as Settings['home'] })}>
          <option value="today">Today</option><option value="upcoming">Upcoming</option><option value="inbox">Inbox</option>
        </select>
      </label>
      {#if uses('statistics')}<label class="setting">
        <span><strong>Daily goal</strong><span class="muted small">Tasks to complete on a day, 0 for no goal</span></span>
        <input class="field" type="number" min="0" max="99" required value={current.goal}
          onchange={(event) => { if (event.currentTarget.reportValidity()) updateSettings({ goal: event.currentTarget.valueAsNumber }) }} />
      </label>{/if}
      {#if uses('plan')}
        <label class="setting">
          <span><strong>Suggest planning my day</strong><span class="muted small">On Today, until you’ve planned it</span></span>
          <input type="checkbox" checked={current.plan_hint} onchange={(event) => updateSettings({ plan_hint: event.currentTarget.checked })} />
        </label>
      {/if}
    </section>
    <Features />
    <Notifications />
    {#if onAndroid}
      <section>
        <h2><Icon name="phone" />Android app</h2>
        <label class="setting">
          <span><strong>Open pages in the app</strong><span class="muted small">Only in this browser. Some browsers ask first, or need a tap.</span></span>
          <select class="field" value={appChoice.value} onchange={(event) => (appChoice.value = event.currentTarget.value as typeof appChoice.value)}>
            <option value="ask">Show banner</option><option value="always">Automatically open</option><option value="never">Never</option>
          </select>
        </label>
      </section>
    {/if}
    <section>
      <h2><Icon name="keyboard" />Keyboard</h2>
      <label class="setting">
        <span><strong>Shortcuts of a single letter</strong><span class="muted small">Such as q to add a task. Turn them off if you hit them by accident, or use your voice to type. For this device only.</span></span>
        <input type="checkbox" checked={lettersWork()} onchange={(event) => (letterKeys.value = event.currentTarget.checked ? 'on' : 'off')} />
      </label>
    </section>
  {/if}
</div>

<style>
  .name { min-width: 0; overflow-wrap: anywhere; }
  .revoke { flex-wrap: nowrap; align-items: flex-start; line-height: 1.4; }
  .revoke input { flex: none; margin-top: 2px; }
  .page { max-width: 680px; }
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  form { display: grid; gap: 12px; justify-items: start; max-width: 400px; }
  form label { width: 100%; }
  .muted + form, .muted + .btn { margin-top: 12px; }
  .inline { display: flex; gap: 8px; }
  .address { margin-top: 12px; }
  .address + p { margin-top: 5px; }
  .buttons { gap: 8px; margin-top: 12px; }
  .intro { margin: -8px 0 20px; }
  .line { flex-wrap: wrap; gap: 10px 20px; }
  .line .grow { flex-basis: 260px; }
  .line .btn { margin-top: 0; }
  .error { color: var(--danger); }
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 10px 20px; min-height: 58px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  .setting strong { display: block; font-weight: 500; }
  .setting .field { width: 210px; flex: none; }
  .setting [type='checkbox'] { width: 20px; height: 20px; flex: none; }
  .setting [type='number'] { width: 84px; }
  .choices { display: flex; padding: 3px; border-radius: 9px; background: var(--bg-hover); }
  .choices label { padding: 5px 13px; border-radius: 7px; font-size: 14px; cursor: pointer; }
  .choices label:has(:checked) { background: var(--bg-chosen); font-weight: 600; box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  .choices input { position: absolute; opacity: 0; pointer-events: none; }
  .choices label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (max-width: 760px) {
    .setting:has(:global([role=radiogroup])) { flex-direction: column; align-items: flex-start; }
    /* As wide as what is chosen from, which leaves the most room for what it's about. */
    .setting select.field { width: auto; max-width: 55%; }
  }
</style>
