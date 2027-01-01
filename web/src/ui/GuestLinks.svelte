<script lang="ts">
  // Links that let people without an account use a project.
  import { givesFocusBack } from '../lib/focus'
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { formatDate, formatMoment, localDate } from '../lib/dates'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import type { Project } from '../lib/types'
  import CopyLink from './CopyLink.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import Modal from './Modal.svelte'
  import Loading from './Loading.svelte'

  interface Can { view: boolean; add: boolean; change: boolean; complete: boolean; clear: boolean; done: boolean }
  interface GuestLink {
    id: string
    token: string
    name: string
    can: Can
    has_password: boolean
    enabled: boolean
    expires_at: number | null
    last_used_at: number | null
  }

  let { project }: { project: Project } = $props()

  const PRESETS: { name: string; icon: IconName; text: string; can: Can }[] = [
    { name: 'Look only', icon: 'list', text: 'See tasks', can: { view: true, add: false, change: false, complete: false, clear: false, done: true } },
    { name: 'Shopping list', icon: 'check', text: 'Add and check off', can: { view: true, add: true, change: false, complete: true, clear: false, done: true } },
    { name: 'Drop box', icon: 'inbox', text: 'Add without seeing', can: { view: false, add: true, change: false, complete: false, clear: false, done: true } },
    { name: 'Everything', icon: 'edit', text: 'Also change and clean up', can: { view: true, add: true, change: true, complete: true, clear: true, done: true } },
  ]
  const PERMISSIONS: [keyof Can, string][] = [['view', 'See tasks'], ['done', 'See checked off tasks'], ['add', 'Add tasks'], ['complete', 'Check off tasks'], ['change', 'Change tasks'], ['clear', 'Delete checked off tasks']]
  const DAY = 86_400_000
  const PERIODS: [number, string][] = [[DAY, 'In 1 day'], [7 * DAY, 'In 7 days'], [30 * DAY, 'In 30 days'], [365 * DAY, 'In a year'], [0, 'Never'], [-1, 'On a date…']]
  const same = (a: Can, b: Can) => PERMISSIONS.every(([key]) => a[key] === b[key] || (key === 'done' && !a.view))
  const local = (at: number) => new Date(at - new Date(at).getTimezoneOffset() * 60_000).toISOString().slice(0, 16)

  let links = $state<GuestLink[]>([])
  let error = $state('')
  let busy = $state(false)
  /** The one that is being changed, or `new`. */
  let editing = $state<string | null>(null)

  let name = $state('')
  let can = $state<Can>({ ...PRESETS[1].can })
  let period = $state(0)
  let moment = $state('')
  let protect = $state(false)
  let password = $state('')
  const current = $derived(links.find(({ id }) => id === editing))
  const preset = $derived(PRESETS.find((preset) => same(preset.can, can)))

  let loading = $state(true)
  async function load() {
    try {
      links = await api<GuestLink[]>('GET', `/projects/${project.id}/links`)
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
    loading = false
  }
  untrack(load)

  function edit(link?: GuestLink) {
    editing = link?.id ?? 'new'
    name = link?.name ?? ''
    can = { ...(link?.can ?? PRESETS[1].can) }
    period = link?.expires_at ? -1 : 0
    moment = local(link?.expires_at ?? Date.now() + 7 * DAY)
    protect = link?.has_password ?? false
    password = ''
  }
  function permit(key: keyof Can, on: boolean) {
    can[key] = on
    // Those make no sense without seeing the tasks.
    if (key === 'view' && !on) can.change = can.complete = can.clear = false
    if (key !== 'view' && key !== 'add' && on) can.view = true
    if (key === 'done' && !on) can.clear = false
    if ((key === 'clear' || key === 'view') && on) can.done = true
  }

  async function save(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    const input: Record<string, unknown> = { ...can, name: name.trim() || preset?.name || 'Guest link' }
    const expires_at = period < 0 ? new Date(moment).getTime() : period ? Date.now() + period : null
    // A time that has passed can stay as it is.
    if (!current || period >= 0 || moment !== local(current.expires_at ?? 0)) input.expires_at = expires_at
    if (!protect) input.password = null
    else if (password) input.password = password
    const saved = current ? await request('PATCH', `/links/${current.id}`, input) : await request('POST', `/projects/${project.id}/links`, input)
    if (saved) {
      editing = null
      await load()
    }
    busy = false
  }
  async function toggle(link: GuestLink, input: HTMLInputElement) {
    if (await request('PATCH', `/links/${link.id}`, { enabled: !link.enabled })) await load()
    // Shows how it still is.
    else input.checked = link.enabled
  }
  async function remove(link: GuestLink) {
    if (!(await askFirst({ title: `Delete the link ${quoted(link.name)}?`, text: 'It stops working for everyone who has it.', button: 'Delete link', danger: true }))) return
    await request('DELETE', `/links/${link.id}`)
    await load()
  }

  const allowed = (link: GuestLink) => {
    const words = PERMISSIONS.filter(([key]) => link.can[key] && key !== 'done').map(([key]) => ({ view: 'See', add: 'add', complete: 'check off', change: 'change', clear: 'delete checked off', done: '' })[key])
    return link.can.view ? `${new Intl.ListFormat('en').format(words as string[])} tasks${link.can.done ? '' : ', without those checked off'}` : 'Only add tasks, without seeing any'
  }
  const expired = ({ expires_at }: GuestLink) => expires_at !== null && expires_at < Date.now()
  const details = (link: GuestLink) => [
    link.has_password && 'Password',
    link.expires_at && `${expired(link) ? 'Expired' : 'Expires'} ${formatMoment(link.expires_at)}`,
    link.last_used_at ? `Last used ${formatDate(localDate(link.last_used_at), store.today).toLowerCase()}` : 'Not used yet',
  ].filter(Boolean).join(' · ')
</script>

{#snippet form()}
  <form onsubmit={save}>
    <div class="presets" role="group" aria-label="What the link is for">
      {#each PRESETS as option (option.name)}
        <button type="button" aria-pressed={same(option.can, can)} onclick={() => (can = { ...option.can })}>
          <Icon name={option.icon} size={18} /><strong>{option.name}</strong><span class="small muted">{option.text}</span>
        </button>
      {/each}
    </div>
    <fieldset>
      <legend>People with the link can</legend>
      <div class="permissions">
        {#each PERMISSIONS as [key, title] (key)}
          <label class="row"><input type="checkbox" checked={can[key] && (key !== 'done' || can.view)} onchange={(event) => permit(key, event.currentTarget.checked)} />{title}</label>
        {/each}
      </div>
    </fieldset>
    <label class="stack">Name
      <input class="field" maxlength="100" placeholder={preset?.name ?? 'Guest link'} bind:value={name} />
      <span class="small muted hint">{can.view ? 'Only you see this.' : 'Shown to people who open the link, instead of the name of the project.'}</span>
    </label>
    <div class="pair">
      <label class="stack">Expires
        <select class="field" bind:value={period}>{#each PERIODS as [value, title] (value)}<option {value}>{title}</option>{/each}</select>
      </label>
      {#if period < 0}<label class="stack">Expires on<input class="field" type="datetime-local" required bind:value={moment} /></label>{/if}
    </div>
    <div>
      <label class="row"><input type="checkbox" bind:checked={protect} />Ask for a password</label>
      {#if protect}
        <!-- Shown, as it's meant to be told to others. -->
        <input class="field password" aria-label="Password of the link" autocomplete="off" required={!current?.has_password} minlength="4" maxlength="256" placeholder={current?.has_password ? 'Unchanged' : 'Something easy to tell'} bind:value={password} />
      {/if}
    </div>
    <div class="row"><button class="btn primary" disabled={busy || !(can.view || can.add)}>{current ? 'Save' : 'Create guest link'}</button><button type="button" class="btn" onclick={() => (editing = null)}>Cancel</button></div>
  </form>
{/snippet}

<section>
  <p class="small muted">For people without an account. Whoever has the link can use this project within the limits you choose.</p>
  {#if loading}<Loading small />{/if}
  {#if error}<p class="muted" role="alert">The guest links couldn’t be loaded: {error}</p>{/if}
  {#if links.length}
    <ul>
      {#each links as link (link.id)}
        <li {@attach givesFocusBack}>
            <div class="row">
              <div class={['grow', { off: !link.enabled || expired(link) }]}>
                <strong class="truncate">{link.name}</strong>
                <p class="small muted">{allowed(link)}</p>
                <p class="small muted">{#if !link.enabled}<b>Turned off</b> · {/if}{details(link)}</p>
              </div>
              <input type="checkbox" role="switch" aria-label="{link.name} works" title={link.enabled ? 'Turn off' : 'Turn on'} checked={link.enabled} onchange={(event) => toggle(link, event.currentTarget)} />
              <button type="button" class="icon-btn" title="Edit" aria-label="Edit {link.name}" onclick={() => edit(link)}><Icon name="edit" size={17} /></button>
              <button type="button" class="icon-btn" title="Delete" aria-label="Delete {link.name}" onclick={() => remove(link)}><Icon name="trash" size={17} /></button>
            </div>
            {#if link.enabled && !expired(link)}<CopyLink link="{location.origin}/shared/{link.token}" label="Guest link" opens={link.can.view ? project.name : link.name} />{/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if !store.server.guest_links}
    <p class="muted small">Guest links are turned off on this server, so these don’t work now.</p>
  {:else}
  <button type="button" class="btn new" onclick={() => edit()}><Icon name="plus" size={16} />New guest link</button>
  {/if}
</section>
{#if editing}
  <Modal title={current ? `Edit “${current.name}”` : 'New guest link'} onclose={() => (editing = null)}>{@render form()}</Modal>
{/if}

<style>
  section { display: grid; gap: 10px; }
  .new { display: flex; align-items: center; gap: 7px; justify-self: start; }
  li { display: grid; gap: 8px; padding: 12px 0; border-top: 1px solid var(--line-soft); line-height: 1.4; }
  li:first-child { border: 0; padding-top: 2px; }
  li strong { display: block; }
  .off { opacity: 0.6; }
  [type='checkbox'] { width: 18px; height: 18px; flex: none; margin: 0; }
  form { display: grid; gap: 17px; padding: 10px 18px 18px; }
  .presets { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .presets button { display: grid; grid-template-columns: auto 1fr; gap: 0 8px; align-items: center; align-content: center; padding: 9px 11px; border: 1px solid var(--line); border-radius: 9px; }
  .presets button > span { grid-column: 2; }
  .presets button :global(svg) { color: var(--accent); }
  .presets strong { font-size: 14px; }
  .presets button:hover { background: var(--bg-hover); }
  .presets [aria-pressed='true'] { border-color: var(--accent); background: var(--accent-soft); }
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; margin-bottom: 8px; font-weight: 600; font-size: 14px; }
  .permissions, .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 9px 12px; }
  .hint { font-weight: 400; }
  .field { min-width: 0; height: 40px; }
  .password { margin-top: 9px; }
</style>
