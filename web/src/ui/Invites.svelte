<script lang="ts">
  // The open invite links for an account or a project, and creating new ones.
  import { givesFocusBack } from '../lib/focus'
  import { tick, untrack } from 'svelte'
  import { api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { askFirst } from '../lib/question.svelte'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  interface Invite {
    token: string
    expires_at: number
    max_uses: number
    uses: number
  }
  interface Props {
    /** Where the server lists and creates them. */
    path: string
    /** Whether the form for a new link is shown. */
    adding?: boolean
    /** Instead of only hiding the form. */
    oncancel?: () => void
    /** How many people there are, as one may have used a link. */
    used?: number
    /** Who to send it to, if that's known. */
    to?: string
  }
  let { path, adding = $bindable(false), oncancel, used, to = '' }: Props = $props()

  const HOUR = 3_600_000
  const DAY = 24 * HOUR
  const YEAR = 365 * DAY
  const PERIODS: [number, string][] = [[HOUR, 'In 1 hour'], [DAY, 'In 1 day'], [7 * DAY, 'In 7 days'], [30 * DAY, 'In 30 days'], [0, 'On a date…']]

  let invites = $state<Invite[]>([])
  let error = $state('')
  let period = $state(7 * DAY)
  /** For a time of choice. */
  let moment = $state('')
  let uses = $state(1)
  let email = $state('')
  let busy = $state(false)
  let list = $state<HTMLElement>()

  /** What a `datetime-local` field understands. */
  const local = (at: number) => new Date(at - new Date(at).getTimezoneOffset() * 60_000).toISOString().slice(0, 16)

  let loading = $state(true)
  async function load() {
    try {
      invites = await api<Invite[]>('GET', path)
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
    loading = false
  }
  $effect(() => {
    if (adding && to && store.server.mail) email = to
  })
  $effect(() => {
    void used
    untrack(load)
  })

  async function create(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    const expires_at = period ? Date.now() + period : new Date(moment).getTime()
    const made = await request<{ token: string; mail_error?: string }>('POST', path, { expires_at, max_uses: uses, email: email || undefined })
    if (made) {
      if (made.mail_error) toast(`The link is ready, but the email wasn’t sent. ${made.mail_error}`, { error: true })
      else if (email) toast(`Sent to ${email}`)
      email = ''
      adding = false
      period = 7 * DAY
      uses = 1
      await load()
      await tick()
      // The form is gone, and the link is there to copy.
      list?.querySelector<HTMLElement>(`[data-token="${CSS.escape(made.token)}"] .btn`)?.focus()
    }
    busy = false
  }
  async function revoke(token: string) {
    if (!(await askFirst({ title: 'Revoke this invite?', text: 'Whoever still has the link can’t use it anymore.', button: 'Revoke invite', danger: true }))) return
    await request('DELETE', `/invites/${token}`)
    await load()
  }
</script>

{#if adding}
  <form onsubmit={create} {@attach givesFocusBack}>
    <label class="stack">Expires
      <select class="field" data-autofocus {@attach (element) => element.focus()} bind:value={period} onchange={() => (moment ||= local(Date.now() + 7 * DAY))}>
        {#each PERIODS as [value, name] (value)}<option {value}>{name}</option>{/each}
      </select>
    </label>
    <label class="stack">Number of uses
      <input class="field" type="number" required min="1" max="1000" step="1" bind:value={uses} />
    </label>
    {#if !period}
      <label class="stack wide">Expires on
        <input class="field" type="datetime-local" required min={local(Date.now() + 60_000)} max={local(Date.now() + YEAR)} bind:value={moment} />
      </label>
    {/if}
    {#if store.server.mail}
      <label class="stack wide">Send it by email
        <input class="field" type="email" placeholder="Optional, you can also copy the link" bind:value={email} />
      </label>
    {/if}
    <div class="row wide">
      <button class="btn primary" aria-busy={busy} disabled={busy}>{email ? 'Create and send link' : 'Create link'}</button>
      <button type="button" class="btn" onclick={() => (oncancel ? oncancel() : (adding = false))}>Cancel</button>
    </div>
  </form>
{/if}
{#if loading}<Loading small />{/if}
{#if error}<p class="muted" role="alert">The invite links couldn’t be loaded: {error}</p>{/if}
{#if invites.length}
  <ul bind:this={list}>
    {#each invites as { token, expires_at, max_uses, uses } (token)}
      <li data-token={token} {@attach givesFocusBack}>
        <div class="row">
          <div class="grow"><CopyLink link="{location.origin}/invite/{token}" opens="Invite link" /></div>
          <button type="button" class="icon-btn" title="Revoke" aria-label="Revoke invite" onclick={() => revoke(token)}><Icon name="trash" /></button>
        </div>
        <span class="small muted">{max_uses === 1 ? 'Works once' : `Used ${uses} of ${max_uses} times`} · Expires {formatMoment(expires_at)}</span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  form { display: grid; grid-template-columns: 1fr 1fr; align-items: start; gap: 12px; max-width: 480px; padding: 14px; border: 1px solid var(--line); border-radius: 10px; }
  .wide { grid-column: 1 / -1; }
  /* Browsers give each type of field a height of its own. */
  .field { width: 100%; min-width: 0; height: 40px; }
  li { padding: 9px 0; line-height: 1.35; }
</style>
