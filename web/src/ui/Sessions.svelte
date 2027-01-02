<script lang="ts">
  // Where the user is signed in.
  import { givesFocusBack } from '../lib/focus'
  import { api } from '../lib/api'
  import { formatDate, localDate } from '../lib/dates'
  import { describeDevice } from '../lib/device'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  interface Session {
    id: string
    user_agent: string
    created_at: number
    last_used_at: number
    current: boolean
  }

  let sessions = $state<Session[]>([])
  let error = $state('')
  const devices = $derived(sessions.map((session) => ({ ...session, ...describeDevice(session.user_agent) })))

  async function load() {
    try {
      sessions = await api<Session[]>('GET', '/me/sessions')
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
  }
  load()

  async function end(id: string, name: string) {
    if (!(await request('DELETE', `/me/sessions/${id}`))) return
    toast(`${name} is signed out`)
    load()
  }
  async function endOthers() {
    if (!(await request('DELETE', '/me/sessions'))) return
    toast('Other devices are signed out')
    load()
  }

  const day = (at: number) => {
    const text = formatDate(localDate(at), store.today)
    return text === 'Today' || text === 'Yesterday' ? text.toLowerCase() : text
  }
  function active(at: number) {
    const minutes = Math.floor((Date.now() - at) / 60_000)
    if (minutes < 5) return 'Active now'
    if (minutes < 60) return `Active ${minutes} minutes ago`
    return `Last active ${day(at)}`
  }
</script>

<section>
  <h2><Icon name="devices" />Devices</h2>
  <p class="muted">Everywhere you are signed in. Don’t recognize one? Sign it out{store.user?.demo_until ? '' : ', and choose a new password'}.</p>
  {#if error}<p class="muted" role="alert">The list couldn’t be loaded: {error}</p>{/if}
  {#if !sessions.length && !error}<Loading small />{/if}
  <ul>
    {#each devices as { name, mobile, ...session } (session.id)}
      <li {@attach givesFocusBack}>
        <span class="icon"><Icon name={mobile ? 'phone' : 'computer'} size={20} /></span>
        <div class="grow">
          <strong title={session.user_agent}>{name}</strong>
          <p class="small muted">
            {#if session.current}<span class="current">This device</span>{:else}{active(session.last_used_at)}{/if} · Signed in {day(session.created_at)}
          </p>
        </div>
        {#if !session.current}
          <button type="button" class="btn" aria-label="Sign out {name}" onclick={() => end(session.id, name)}>Sign out</button>
        {/if}
      </li>
    {/each}
  </ul>
  {#if sessions.length > 2}<button type="button" class="btn all" onclick={endOthers}>Sign out all other devices</button>{/if}
</section>

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { list-style: none; margin: 10px 0 0; padding: 0; }
  li { display: flex; align-items: center; gap: 13px; padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  .icon { display: grid; place-items: center; flex: none; width: 38px; height: 38px; border-radius: 10px; background: var(--bg-hover); color: var(--muted); }
  .current { color: var(--accent); font-weight: 600; }
  .all { margin-top: 14px; }
</style>
