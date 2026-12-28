<script lang="ts">
  import { api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { showError } from '../lib/toasts.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import CopyLink from '../ui/CopyLink.svelte'
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import Popover from '../ui/Popover.svelte'

  interface Account { id: string; email: string; name: string; is_admin: boolean; disabled: boolean }
  let data = $state<{ users: Account[]; invites: { token: string; expires_at: number }[] }>()
  let reset = $state<{ name: string; link: string }>()

  const load = () => api<typeof data>('GET', '/admin').then((result) => (data = result)).catch(showError)
  load()

  async function invite() {
    await request('POST', '/invites')
    await load()
  }
  async function revoke(token: string) {
    await request('DELETE', `/invites/${token}`)
    await load()
  }
  async function update(user: Account, input: Partial<Account>) {
    await request('PATCH', `/admin/users/${user.id}`, input)
    await load()
  }
  async function resetPassword(user: Account) {
    const result = await request<{ token: string }>('POST', `/admin/users/${user.id}/reset`)
    if (result) reset = { name: user.name, link: `${location.origin}/reset/${result.token}` }
  }
</script>

<div class="page">
  <header>
    <h1>People and invites</h1>
    <button type="button" class="btn primary" onclick={invite}><Icon name="plus" size={16} />Invite someone</button>
  </header>
  {#if data?.invites.length}
    <h2>Open invites</h2>
    <p class="muted small">Every link creates one account. Send it to the person you want to invite.</p>
    <ul>
      {#each data.invites as { token, expires_at } (token)}
        <li class="row">
          <div class="grow"><CopyLink link="{location.origin}/invite/{token}" /><span class="small muted">Expires {formatMoment(expires_at)}</span></div>
          <button type="button" class="icon-btn" title="Revoke" aria-label="Revoke invite" onclick={() => revoke(token)}><Icon name="trash" /></button>
        </li>
      {/each}
    </ul>
  {/if}
  <h2>Accounts</h2>
  <ul>
    {#each data?.users ?? [] as user (user.id)}
      <li class={['row', { disabled: user.disabled }]}>
        <Avatar id={user.id} name={user.name} size={32} />
        <span class="grow truncate">{user.name}<br /><span class="small muted">{user.email}</span></span>
        <span class="small muted">{user.disabled ? 'Disabled' : user.is_admin ? 'Administrator' : ''}</span>
        {#if user.id !== store.user?.id}
          <Popover label="Actions for {user.name}">
            {#snippet button()}<Icon name="more" />{/snippet}
            {#snippet children(close)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="menu" onclick={close}>
                <button type="button" onclick={() => update(user, { is_admin: !user.is_admin })}>{user.is_admin ? 'Remove administrator' : 'Make administrator'}</button>
                <button type="button" onclick={() => resetPassword(user)}>Create password reset link</button>
                <button type="button" class={{ danger: !user.disabled }} onclick={() => update(user, { disabled: !user.disabled })}>{user.disabled ? 'Enable account' : 'Disable account'}</button>
              </div>
            {/snippet}
          </Popover>
        {/if}
      </li>
    {/each}
  </ul>
</div>
{#if reset}
  <Modal title="Password reset" onclose={() => (reset = undefined)}>
    <div class="reset"><p>Send this link to {reset.name}. It works once, for 24 hours.</p><CopyLink link={reset.link} /></div>
  </Modal>
{/if}

<style>
  h2 { margin-top: 26px; }
  li { padding: 9px 2px; border-bottom: 1px solid var(--line); line-height: 1.35; }
  .disabled { opacity: 0.6; }
  .reset { display: grid; gap: 12px; padding: 10px 18px 18px; }
</style>
