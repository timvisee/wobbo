<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, type Account, type People } from '../../lib/admin'
  import { timeLeft } from '../../lib/demo'
  import { format, localDate } from '../../lib/dates'
  import { askFirst } from '../../lib/question.svelte'
  import { store } from '../../lib/store.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import Avatar from '../Avatar.svelte'
  import CopyLink from '../CopyLink.svelte'
  import Icon from '../Icon.svelte'
  import Invites from '../Invites.svelte'
  import Modal from '../Modal.svelte'
  import Popover from '../Popover.svelte'
  import { log } from './shared.svelte'
  import Loading from '../Loading.svelte'

  const SORTS = { active: 'Last active', joined: 'Newest first', name: 'Name', completed: 'Most completed', tasks: 'Most open tasks' }
  const FILTERS = { '': 'Everyone', admins: 'Administrators', disabled: 'Disabled', demo: 'Demo accounts' }
  let data = $state.raw<People>()
  /** With the links that still work, and the form for a new one. */
  let dialog = $state(false)
  let adding = $state(true)
  let reset = $state<{ name: string; link: string }>()
  let deleting = $state<Account>()
  let typed = $state('')
  /** A demo account to turn into a normal one. */
  let keeping = $state<Account>()
  let text = $state('')
  /** What to search for, once typing stops. */
  let words = $state('')
  let sort = $state<keyof typeof SORTS>('active')
  let only = $state<keyof typeof FILTERS>('')
  let busy = $state(false)
  let failed = $state(false)

  // There can be very many people, so this gets a part at a time.
  const query = $derived(`${new URLSearchParams({ q: words, sort, only })}`)
  $effect(() => {
    const wanted = text.trim()
    const timer = setTimeout(() => (words = wanted), 200)
    return () => clearTimeout(timer)
  })
  async function load() {
    const wanted = query
    const result = await ask<People>('GET', `/admin/users?${wanted}`)
    if (wanted !== query) return
    data = result ?? data
    failed = !data
  }
  $effect(() => {
    void query
    void load()
  })
  async function more() {
    const wanted = query
    busy = true
    const next = await ask<People>('GET', `/admin/users?${wanted}&offset=${data!.users.length}`)
    if (next && wanted === query) {
      // The order may have changed in between.
      const known = new Set(data!.users.map(({ id }) => id))
      data = { ...next, users: [...data!.users, ...next.users.filter(({ id }) => !known.has(id))] }
    }
    busy = false
  }

  async function act(method: string, user: Account, path = '', body?: unknown, done?: string) {
    const result = await ask(method, `/admin/users/${user.id}${path}`, body)
    // Keep the place in the list.
    const isGone = result && method === 'DELETE'
    const next = isGone ? undefined : await ask<Account>('GET', `/admin/users/${user.id}`)
    if (data && (next || isGone)) {
      const users = data.users.flatMap((other) => (other.id === user.id ? (next ?? []) : other))
      data = { ...data, users, total: data.total - (isGone ? 1 : 0) }
    }
    if (result && done) toast(done)
    return result
  }
  /** Can be undone, as these are next to each other in the menu. */
  async function set(user: Account, input: { is_admin: boolean } | { disabled: boolean }, done: string) {
    const before = 'is_admin' in input ? { is_admin: user.is_admin } : { disabled: user.disabled }
    if (await act('PATCH', user, '', input)) toast(done, { undo: () => void act('PATCH', user, '', before) })
  }
  async function resetPassword(user: Account) {
    const result = await ask<{ token: string }>('POST', `/admin/users/${user.id}/reset`)
    if (result) reset = { name: user.name, link: `${location.origin}/reset/${result.token}` }
  }
  async function clearTwoStep(user: Account) {
    if (!(await askFirst({ title: `Turn off two-step sign-in for ${user.name}?`, text: 'For when they lost their phone and backup codes. Make sure that it’s really them who asks, as their password is enough to sign in after this.', button: 'Turn off', danger: true }))) return
    await act('DELETE', user, '/two-step', undefined, `${user.name} can sign in with only a password now`)
  }
  async function remove(event: SubmitEvent) {
    event.preventDefault()
    if (await act('DELETE', deleting!, '', undefined, `The account of ${deleting!.name} is deleted`)) deleting = undefined
  }
  async function keepAccount(event: SubmitEvent) {
    event.preventDefault()
    const user = keeping!
    const result = await act('POST', user, '/keep', { email: typed }) as { token: string | null } | undefined
    if (!result) return
    keeping = undefined
    toast(`${user.name} has a regular account now`)
    if (result.token) reset = { name: user.name, link: `${location.origin}/reset/${result.token}` }
  }
  async function signOutEveryone() {
    if (!(await askFirst({ title: 'Sign out everyone else?', text: 'On all of their devices. They can sign in again.', button: 'Sign out everyone', danger: true }))) return
    if (await ask('POST', '/admin/sign-out')) toast('Everyone else is signed out')
    await load()
  }
  const facts = (user: Account) => [
    user.demo_until && (user.is_example ? 'In the examples, stays as long as the last demo' : `Deleted in ${timeLeft(user.demo_until, Date.now())}`),
    user.last_active_at ? `Active ${ago(user.last_active_at, Date.now(), store.today)}` : 'Never signed in',
    `Joined ${format(localDate(user.created_at), { day: 'numeric', month: 'short', year: 'numeric' })}`,
    user.has_sso && 'Single sign-on',
    user.two_step && 'Two-step sign-in',
  ].filter(Boolean).join(' · ')
</script>

{#if dialog}
  <Modal title="Invite someone" onclose={() => (dialog = false)}>
    <div class="invites">
      <p class="muted small">Send a link to the people you want to invite. Every use creates one account.</p>
      {#if !adding}<button type="button" class="btn" onclick={() => (adding = true)}><Icon name="plus" size={16} />New link</button>{/if}
      <Invites path="/invites" bind:adding oncancel={() => (dialog = false)} />
    </div>
  </Modal>
{/if}
<section>
  <div class="row head">
    <h2 class="grow">Accounts{#if data}<span class="muted count">{data.total.toLocaleString()}</span>{/if}</h2>
    <button type="button" class="btn primary" onclick={() => { dialog = adding = true }}><Icon name="plus" size={16} />Invite someone</button>
  </div>
  <div class="row tools">
    <input class="field" type="search" placeholder="Find someone" aria-label="Find someone" bind:value={text} />
    <select class="field" aria-label="Which" bind:value={only}>
      {#each Object.entries(FILTERS).filter(([value]) => value !== 'demo' || data?.demo || only === 'demo') as [value, name] (value)}<option {value}>{name}</option>{/each}
    </select>
    <select class="field" aria-label="Order" bind:value={sort}>
      {#each Object.entries(SORTS) as [value, name] (value)}<option {value}>{name}</option>{/each}
    </select>
  </div>
  <ul>
    {#each data?.users ?? [] as user (user.id)}
      <li class={{ disabled: user.disabled }}>
        <Avatar id={user.id} name={user.name} size={36} />
        <div class="grow">
          <p class="truncate"><strong>{user.name}</strong>
            {#if user.id === store.user?.id}<span class="tag">You</span>{/if}
            {#if user.demo_until}<span class="tag demo">Demo</span>{/if}
            {#if user.is_admin}<span class="tag accent">Administrator</span>{/if}
            {#if user.disabled}<span class="tag danger">Disabled</span>{/if}</p>
          <p class="small muted truncate">{user.email}</p>
          <p class="small muted">{facts(user)}</p>
        </div>
        <dl>
          <div title="Open tasks in those projects, and in their inbox"><dt>Open</dt><dd>{user.open_tasks.toLocaleString()}</dd></div>
          <div title="In the last 30 days"><dt>Done</dt><dd>{user.completed.toLocaleString()}</dd></div>
          <div title="Their own, and those shared with them"><dt>Projects</dt><dd>{user.projects.toLocaleString()}</dd></div>
          <div title="Where they are signed in"><dt>Devices</dt><dd>{user.sessions.toLocaleString()}</dd></div>
        </dl>
        {#if user.id !== store.user?.id}
          <Popover label="Actions for {user.name}">
            {#snippet button()}<Icon name="more" />{/snippet}
            {#snippet children(close)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="menu" onclick={close}>
                <a href="/admin/log" onclick={() => (log.person = { id: user.id, name: user.name })}><Icon name="list" size={16} />Show in the log</a>
                <!-- Otherwise this is up to the provider for single sign-on. -->
                {#if user.demo_until}
                  <button type="button" onclick={() => { typed = ''; keeping = user }}><Icon name="user" size={16} />Make regular account…</button>
                {:else if !(data?.admin_by_group && user.has_sso)}
                  <button type="button" onclick={() => set(user, { is_admin: !user.is_admin }, `${user.name} is ${user.is_admin ? 'no longer' : 'now'} an administrator`)}><Icon name="shield" size={16} />{user.is_admin ? 'Remove administrator' : 'Make administrator'}</button>
                {/if}
                {#if data?.password_login && !user.demo_until}
                  <button type="button" onclick={() => resetPassword(user)}><Icon name="key" size={16} />Create password reset link</button>
                {/if}
                {#if user.two_step}
                  <button type="button" onclick={() => clearTwoStep(user)}><Icon name="phone" size={16} />Turn off two-step sign-in…</button>
                {/if}
                {#if user.sessions}
                  <button type="button" onclick={() => act('POST', user, '/sign-out', undefined, `${user.name} is signed out`)}><Icon name="logout" size={16} />Sign out everywhere</button>
                {/if}
                <hr />
                <button type="button" class={{ danger: !user.disabled }} onclick={() => set(user, { disabled: !user.disabled }, user.disabled ? `${user.name} can sign in again` : `${user.name} is signed out, and can’t sign in anymore`)}><Icon name="lock" size={16} />{user.disabled ? 'Enable account' : 'Disable account'}</button>
                {#if user.disabled || user.demo_until}
                  <button type="button" class="danger" onclick={() => { typed = ''; deleting = user }}><Icon name="trash" size={16} />Delete account…</button>
                {/if}
              </div>
            {/snippet}
          </Popover>
        {:else}<span class="space"></span>{/if}
      </li>
    {:else}
      {#if data}<li class="muted">Nobody matches this.</li>{/if}
    {/each}
  </ul>
  {#if !data}<Loading {failed} retry={load} />{/if}
  {#if data && data.users.length < data.total}
    <p class="row rest"><span class="small muted grow">Showing {data.users.length.toLocaleString()} of {data.total.toLocaleString()}</span><button type="button" class="btn" disabled={busy} onclick={more}>Show more</button></p>
  {/if}
</section>
{#if data && data.total > data.users.length || (data?.users.length ?? 0) > 1}
  <section class="row everyone">
    <div class="grow"><h2>Sign out everyone else</h2><p class="small muted">On all of their devices, for example after a leak. They can sign in again.</p></div>
    <button type="button" class="btn danger" onclick={signOutEveryone}>Sign out everyone else</button>
  </section>
{/if}
{#if reset}
  <Modal title="Password reset" onclose={() => (reset = undefined)}>
    <div class="body"><p>Send this link to {reset.name}. It works once, for 24 hours.</p><CopyLink link={reset.link} /></div>
  </Modal>
{/if}
{#if keeping}
  <Modal title="Make {keeping.name} a regular account?" onclose={() => (keeping = undefined)}>
    <form class="body" onsubmit={keepAccount}>
      <p>It isn’t deleted anymore, and gets everything that other accounts have. Everything in it stays.</p>
      <label class="stack">Their email address<input class="field" type="email" required autocomplete="off" bind:value={typed} /></label>
      {#if data?.password_login}<p class="muted small">You get a link to send to them, to choose a password.</p>{/if}
      <button class="btn primary">Make regular account</button>
    </form>
  </Modal>
{/if}
{#if deleting}
  <Modal title="Delete the account of {deleting.name}?" onclose={() => (deleting = undefined)}>
    <form class="body" onsubmit={remove}>
      <p>This deletes their inbox and every project that only they use, for good. Projects that they share go to someone else in them.</p>
      <label class="stack">Type {deleting.email} to confirm<input class="field" autocomplete="off" bind:value={typed} /></label>
      <button class="btn danger" disabled={typed.trim().toLowerCase() !== deleting.email}>Delete account</button>
    </form>
  </Modal>
{/if}

<style>
  .everyone { flex-wrap: wrap; gap: 12px 20px; padding: 14px 16px; border: 1px solid color-mix(in srgb, var(--danger) 45%, var(--line)); border-radius: 12px; }
  .everyone .grow { flex-basis: 260px; }
  .invites { display: grid; gap: 12px; padding: 0 18px 18px; }
  .invites .btn { justify-self: start; }
  section { margin-bottom: 38px; }
  h2 { font-size: 17px; }
  .count { margin-left: 8px; font-weight: 400; }
  .head { flex-wrap: wrap; }
  .tools { margin: 12px 0 6px; }
  .rest { padding: 14px 0; }
  .tools { flex-wrap: wrap; }
  .tools input { flex: 1 1 200px; }
  .tools select { width: 165px; flex: none; }
  li { display: flex; align-items: center; gap: 12px; padding: 12px 2px; border-bottom: 1px solid var(--line-soft); line-height: 1.4; }
  .disabled :is(.grow, dl) { opacity: 0.6; }
  .tag { margin-left: 5px; padding: 1px 7px; border-radius: 99px; background: var(--bg-hover); font-size: 12px; color: var(--muted); }
  .tag.accent { background: var(--accent-soft); color: var(--accent); }
  .tag.demo { background: color-mix(in srgb, var(--soon) 18%, transparent); color: var(--text); }
  .tag.danger { color: var(--danger); }
  dl { display: grid; grid-template-columns: repeat(4, 62px); margin: 0; text-align: right; }
  dt { font-size: 12px; color: var(--muted); }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
  .space { width: 32px; }
  .body { display: grid; gap: 14px; padding: 10px 18px 18px; }
  @media (max-width: 760px) {
    .head h2 { flex-basis: 100%; }
    .tools input { flex-basis: 100%; }
    .tools select { flex: 1; width: auto; min-width: 0; }
  }
  /* Also next to the sidebar on a tablet. */
  @media (max-width: 1000px) {
    li { flex-wrap: wrap; }
    dl { order: 1; width: 100%; padding-left: 48px; grid-template-columns: repeat(4, 1fr); text-align: left; }
  }
</style>
