<script lang="ts">
  import { ago } from '../../lib/activity'
  import { ask, type Account, type People } from '../../lib/admin'
  import { format, localDate } from '../../lib/dates'
  import { store } from '../../lib/store.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import Avatar from '../Avatar.svelte'
  import CopyLink from '../CopyLink.svelte'
  import Icon from '../Icon.svelte'
  import Invites from '../Invites.svelte'
  import Modal from '../Modal.svelte'
  import Popover from '../Popover.svelte'

  const SORTS = {
    joined: { name: 'Newest first', by: (a: Account, b: Account) => b.created_at - a.created_at },
    active: { name: 'Last active', by: (a: Account, b: Account) => (b.last_active_at ?? 0) - (a.last_active_at ?? 0) },
    completed: { name: 'Most completed', by: (a: Account, b: Account) => b.completed - a.completed },
    tasks: { name: 'Most open tasks', by: (a: Account, b: Account) => b.open_tasks - a.open_tasks },
    name: { name: 'Name', by: (a: Account, b: Account) => a.name.localeCompare(b.name) },
  }
  let data = $state.raw<People>()
  let inviting = $state(false)
  let reset = $state<{ name: string; link: string }>()
  let deleting = $state<Account>()
  let typed = $state('')
  let query = $state('')
  let sort = $state<keyof typeof SORTS>('active')

  const load = async () => { data = (await ask<People>('GET', '/admin')) ?? data }
  void load()
  const shown = $derived((data?.users ?? [])
    .filter(({ name, email }) => `${name} ${email}`.toLowerCase().includes(query.trim().toLowerCase()))
    .sort(SORTS[sort].by))

  async function act(method: string, user: Account, path = '', body?: unknown, done?: string) {
    const result = await ask(method, `/admin/users/${user.id}${path}`, body)
    await load()
    if (result && done) toast(done)
    return result
  }
  async function resetPassword(user: Account) {
    const result = await ask<{ token: string }>('POST', `/admin/users/${user.id}/reset`)
    if (result) reset = { name: user.name, link: `${location.origin}/reset/${result.token}` }
  }
  async function remove(event: SubmitEvent) {
    event.preventDefault()
    if (await act('DELETE', deleting!, '', undefined, `The account of ${deleting!.name} is gone`)) deleting = undefined
  }
  async function signOutEveryone() {
    if (!confirm('Sign out everyone except you, on all of their devices? They can sign in again.')) return
    if (await ask('POST', '/admin/sign-out')) toast('Everyone else is signed out')
    await load()
  }
  const facts = (user: Account) => [
    user.last_active_at ? `Active ${ago(user.last_active_at, Date.now(), store.today)}` : 'Never signed in',
    `Joined ${format(localDate(user.created_at), { day: 'numeric', month: 'short', year: 'numeric' })}`,
    user.has_sso && 'Single sign-on',
  ].filter(Boolean).join(' · ')
</script>

<section>
  <div class="row"><h2 class="grow">Invites</h2><button type="button" class="btn primary" onclick={() => (inviting = true)}><Icon name="plus" size={16} />Invite someone</button></div>
  <p class="muted small">Send a link to the people you want to invite. Every use creates one account.</p>
  <Invites path="/invites" bind:adding={inviting} />
</section>
<section>
  <div class="row">
    <h2 class="grow">Accounts{#if data}<span class="muted count">{data.users.length}</span>{/if}</h2>
    <button type="button" class="btn" onclick={signOutEveryone}>Sign out everyone else</button>
  </div>
  <div class="row tools">
    <input class="field" type="search" placeholder="Find someone" aria-label="Find someone" bind:value={query} />
    <select class="field" aria-label="Order" bind:value={sort}>
      {#each Object.entries(SORTS) as [value, { name }] (value)}<option {value}>{name}</option>{/each}
    </select>
  </div>
  <ul>
    {#each shown as user (user.id)}
      <li class={{ disabled: user.disabled }}>
        <Avatar id={user.id} name={user.name} size={36} />
        <div class="grow">
          <p class="truncate"><strong>{user.name}</strong>
            {#if user.id === store.user?.id}<span class="tag">You</span>{/if}
            {#if user.is_admin}<span class="tag accent">Administrator</span>{/if}
            {#if user.disabled}<span class="tag danger">Disabled</span>{/if}</p>
          <p class="small muted truncate">{user.email}</p>
          <p class="small muted">{facts(user)}</p>
        </div>
        <dl>
          <div><dt>Open</dt><dd>{user.open_tasks.toLocaleString()}</dd></div>
          <div title="In the last 30 days"><dt>Done</dt><dd>{user.completed.toLocaleString()}</dd></div>
          <div><dt>Projects</dt><dd>{user.projects.toLocaleString()}</dd></div>
          <div title="Where they are signed in"><dt>Devices</dt><dd>{user.sessions.toLocaleString()}</dd></div>
        </dl>
        {#if user.id !== store.user?.id}
          <Popover label="Actions for {user.name}">
            {#snippet button()}<Icon name="more" />{/snippet}
            {#snippet children(close)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="menu" onclick={close}>
                <!-- Otherwise this is up to the provider for single sign-on. -->
                {#if !(data?.admin_by_group && user.has_sso)}
                  <button type="button" onclick={() => act('PATCH', user, '', { is_admin: !user.is_admin })}><Icon name="shield" size={16} />{user.is_admin ? 'Remove administrator' : 'Make administrator'}</button>
                {/if}
                {#if data?.password_login}
                  <button type="button" onclick={() => resetPassword(user)}><Icon name="key" size={16} />Create password reset link</button>
                {/if}
                {#if user.sessions}
                  <button type="button" onclick={() => act('POST', user, '/sign-out', undefined, `${user.name} is signed out`)}><Icon name="logout" size={16} />Sign out everywhere</button>
                {/if}
                <hr />
                <button type="button" class={{ danger: !user.disabled }} onclick={() => act('PATCH', user, '', { disabled: !user.disabled })}><Icon name="lock" size={16} />{user.disabled ? 'Enable account' : 'Disable account'}</button>
                {#if user.disabled}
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
</section>
{#if reset}
  <Modal title="Password reset" onclose={() => (reset = undefined)}>
    <div class="body"><p>Send this link to {reset.name}. It works once, for 24 hours.</p><CopyLink link={reset.link} /></div>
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
  section { margin-bottom: 38px; }
  h2 { font-size: 17px; }
  .count { margin-left: 8px; font-weight: 400; }
  .tools { margin: 12px 0 6px; }
  .tools select { width: 190px; flex: none; }
  li { display: flex; align-items: center; gap: 12px; padding: 12px 2px; border-bottom: 1px solid var(--line-soft); line-height: 1.4; }
  .disabled :is(.grow, dl) { opacity: 0.6; }
  .tag { margin-left: 5px; padding: 1px 7px; border-radius: 99px; background: var(--bg-hover); font-size: 12px; color: var(--muted); }
  .tag.accent { background: var(--accent-soft); color: var(--accent); }
  .tag.danger { color: var(--danger); }
  dl { display: grid; grid-template-columns: repeat(4, 62px); margin: 0; text-align: right; }
  dt { font-size: 12px; color: var(--muted); }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
  .space { width: 32px; }
  .body { display: grid; gap: 14px; padding: 10px 18px 18px; }
  @media (max-width: 760px) {
    li { flex-wrap: wrap; }
    dl { order: 1; width: 100%; padding-left: 48px; grid-template-columns: repeat(4, 1fr); text-align: left; }
  }
</style>
