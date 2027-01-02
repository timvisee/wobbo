<script lang="ts">
  import { store } from '../lib/store.svelte'
  // What to be reminded of, and where. Each way to get notifications is a row
  // of its own, and what to send is the same for all of them.
  import { givesFocusBack } from '../lib/focus'
  import { api } from '../lib/api'
  import { canNotify, disableReminders, enableReminders, pushed, reminders } from '../lib/reminders.svelte'
  import { settings, updateSettings } from '../lib/settings.svelte'
  import { request } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  interface Status {
    /** Whether the server sends anything. */
    allowed: boolean
    /** Whether addresses on the network of the server can be used. */
    local: boolean
    /** Why the last one didn't arrive in this browser. */
    push_problem: string | null
    /** Missing when the server can't send email. */
    email: { address: string; on: boolean; problem: string | null } | null
    ntfy: { url: string; has_token: boolean; problem: string | null } | null
  }

  const BEFORE = [
    [0, 'At the time'],
    [10, '10 minutes before'],
    [30, '30 minutes before'],
    [60, 'An hour before'],
    [120, '2 hours before'],
    [1440, 'A day before'],
  ] as const
  const WHAT = [
    { name: 'notify_assigned', title: 'Someone assigns a task to me', text: "Also when it’s your turn, or when someone adds you to a project or makes you its owner" },
    { name: 'notify_comments', title: 'Someone comments on my tasks', text: 'Those that are assigned to you, or that you added' },
  ] as const

  let data = $state<Status>()
  const load = () => api<Status>('GET', '/me/notifications').then((status) => (data = status)).catch(() => {})
  load()

  let permission = $state(canNotify ? Notification.permission : 'denied')
  let busy = $state(false)
  async function toggle(on: boolean) {
    busy = true
    try {
      await (on ? enableReminders() : disableReminders())
    } catch (error) {
      showError(error)
    }
    busy = false
    if (canNotify) permission = Notification.permission
    load()
  }
  const explained = $derived.by(() => {
    if (!canNotify) return 'Only inside the app while it is open. Notifications in the browser need HTTPS'
    if (reminders.value === 'off' || busy) return 'Notifications in this browser'
    if (permission !== 'granted') return "Only inside the app while it is open, as your browser doesn’t allow notifications"
    if (pushed.value === 'on') return 'Also when Wobbo is closed'
    if (data && !data.allowed) return 'Only while Wobbo is open, as this server sends nothing itself'
    return "Only while Wobbo is open. This browser doesn’t get them when it’s closed"
  })
  /** The app itself can only remind of what is due. */
  const isSent = $derived(pushed.value === 'on' || !!data?.ntfy || !!data?.email?.on)

  const { notify_due, notify_before, notify_overview, notify_overview_at } = $derived(settings())

  let mailing = $state(false)
  async function toggleEmail(input: HTMLInputElement) {
    mailing = true
    await request(input.checked ? 'PUT' : 'DELETE', '/me/notifications/email')
    await load()
    // Also when that failed.
    input.checked = !!data?.email?.on
    mailing = false
  }

  let form = $state<{ url: string; token: string }>()
  let testing = $state<'ntfy' | 'push'>()
  async function save(event: SubmitEvent) {
    event.preventDefault()
    if (!form) return
    const { url, token } = form
    if (!(await request('PUT', '/me/notifications/ntfy', { url, token: token || undefined }))) return
    form = undefined
    load()
  }
  async function test(channel: 'ntfy' | 'push') {
    testing = channel
    const result = await request<{ error: string | null }>('POST', `/me/notifications/${channel}/test`)
    testing = undefined
    if (!result) return
    if (result.error) toast(`That didn’t work. ${result.error}`, { error: true })
    else toast('Sent, it should arrive any moment')
    load()
  }
  async function remove() {
    if (!(await request('DELETE', '/me/notifications/ntfy'))) return
    form = undefined
    load()
  }
</script>

<section>
  <h2><Icon name="bell" />Reminders</h2>
  <div class="setting">
    <label class="grow" for="on-device"><strong>On this device</strong>
      <span class="muted small">{explained}</span>
      {#if data?.push_problem && pushed.value === 'on'}<span class="small problem" role="alert">The last one didn't arrive. {data.push_problem}.</span>{/if}
    </label>
    {#if pushed.value === 'on' && !busy}<button type="button" class="link small" aria-busy={testing === 'push'} disabled={!!testing} aria-label="Send a test to this device" onclick={() => test('push')}>{testing === 'push' ? 'Sending…' : 'Send a test'}</button>{/if}
    <input id="on-device" type="checkbox" disabled={busy} checked={reminders.value === 'on'} onchange={(event) => toggle(event.currentTarget.checked)} />
  </div>
  {#if data?.email}
    <label class="setting">
      <span class="grow"><strong>By email</strong>
        <span class="muted small url">To {data.email.address}</span>
        {#if data.email.problem}<span class="small problem" role="alert">The last one didn’t arrive. {data.email.problem}.</span>{/if}
      </span>
      <input type="checkbox" disabled={mailing} checked={data.email.on} onchange={(event) => toggleEmail(event.currentTarget)} />
    </label>
  {/if}
  {#if data?.allowed && !store.user?.demo_until}
    <div class="setting">
      <span class="grow"><strong>With ntfy</strong>
        <span class="muted small url">{data.ntfy?.url ?? 'A free app for phones and computers, that also works without HTTPS'}</span>
        {#if data.ntfy?.problem}<span class="small problem" role="alert">The last one didn’t arrive. {data.ntfy.problem}.</span>{/if}
      </span>
      {#if data.ntfy && !form}<button type="button" class="link small" aria-busy={testing === 'ntfy'} disabled={!!testing} onclick={() => test('ntfy')}>{testing === 'ntfy' ? 'Sending…' : 'Send a test'}</button>{/if}
      {#if !form}<button type="button" class="link small" aria-label={data.ntfy ? 'Change ntfy' : 'Set up ntfy'} onclick={() => (form = { url: data?.ntfy?.url ?? '', token: '' })}>{data.ntfy ? 'Change' : 'Set up'}</button>{/if}
    </div>
    {#if form}
      <form onsubmit={save} {@attach givesFocusBack}>
        <label class="stack">Topic address<input class="field" type="url" required maxlength="2000" placeholder="https://ntfy.sh/a-name-that-nobody-guesses" bind:value={form.url} aria-describedby="ntfy-hint" {@attach (element) => element.focus()} /></label>
        <p id="ntfy-hint" class="small muted hint">Subscribe to the same topic in the ntfy app. Without a token, anyone who knows its name can read along.{data.local ? '' : ' The address has to be public.'}</p>
        <label class="stack">Access token<input class="field" autocomplete="off" maxlength="500" placeholder={data.ntfy?.has_token ? 'Unchanged' : 'Optional'} bind:value={form.token} /></label>
        <div class="row buttons">
          <button class="btn primary">Save</button>
          <button type="button" class="btn" onclick={() => (form = undefined)}>Cancel</button>
          {#if data.ntfy}<button type="button" class="link small" onclick={remove}>Stop using ntfy</button>{/if}
        </div>
      </form>
    {/if}
  {/if}
  {#if isSent || reminders.value === 'on'}
    <h3>Tell me when</h3>
    <div class="setting">
      <label class="grow" for="notify-due"><strong>A task is due</strong><span class="muted small">For tasks with a time</span></label>
      {#if notify_due}
        <select class="field" aria-label="When to remind" value={notify_before} onchange={(event) => updateSettings({ notify_before: Number(event.currentTarget.value) })}>
          {#each BEFORE as [minutes, name] (minutes)}<option value={minutes}>{name}</option>{/each}
        </select>
      {/if}
      <input id="notify-due" type="checkbox" checked={notify_due} onchange={(event) => updateSettings({ notify_due: event.currentTarget.checked })} />
    </div>
    {#if isSent}
      <div class="setting">
        <label class="grow" for="notify-overview"><strong>My day starts</strong><span class="muted small">What is due today and overdue, if there is anything</span></label>
        {#if notify_overview}
          <input class="field" type="time" required aria-label="Time of the overview" value={notify_overview_at} onchange={(event) => event.currentTarget.value && updateSettings({ notify_overview_at: event.currentTarget.value })} />
        {/if}
        <input id="notify-overview" type="checkbox" checked={notify_overview} onchange={(event) => updateSettings({ notify_overview: event.currentTarget.checked })} />
      </div>
      {#each WHAT as { name, title, text } (name)}
        <label class="setting">
          <span><strong>{title}</strong><span class="muted small">{text}</span></span>
          <input type="checkbox" checked={settings()[name]} onchange={(event) => updateSettings({ [name]: event.currentTarget.checked })} />
        </label>
      {/each}
      <p class="muted small">You’re always told when something stops working, such as syncing.</p>
    {/if}
  {/if}
</section>

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  h3 { margin-top: 18px; font-size: 14px; }
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 10px 16px; min-height: 58px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  .setting strong { display: block; font-weight: 500; }
  .setting [type='checkbox'] { width: 20px; height: 20px; flex: none; }
  .setting .link { flex: none; }
  .setting .field { width: auto; flex: none; }
  .grow { min-width: 0; }
  .grow > span { display: block; }
  .url { overflow-wrap: anywhere; }
  .problem { display: block; color: var(--danger); }
  form { display: grid; gap: 14px; max-width: 440px; margin: 14px 0 18px; }
  .hint { margin-top: -8px; }
  .buttons { gap: 8px; }
  .buttons .link { margin-left: auto; }
</style>
