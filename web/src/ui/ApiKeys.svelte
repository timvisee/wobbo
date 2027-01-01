<script lang="ts">
  // Keys for the public API, and an overview of what it can do.
  import { givesFocusBack } from '../lib/focus'
  import { api } from '../lib/api'
  import { formatDate, formatMoment, localDate } from '../lib/dates'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { activeProjects, project, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import Webhooks from './Webhooks.svelte'
  import Loading from './Loading.svelte'

  type Access = 'add' | 'read' | 'write'
  interface Key {
    id: string
    name: string
    access: Access
    project_ids: string[] | null
    expires_at: number | null
    last_used_at: number | null
  }
  interface Operation {
    summary: string
    'x-access': Access | 'any'
  }

  const ACCESS: Record<Access, [string, string]> = {
    add: ['Only add tasks', 'Can’t see any tasks'],
    read: ['Read', 'Can look, but can’t change anything'],
    write: ['Read and write', 'Can also change and delete'],
  }
  const HOUR_MS = 3_600_000
  const DAY = 24

  let keys = $state<Key[]>()
  let loading = $state(true)
  let error = $state('')
  const load = () => api<Key[]>('GET', '/me/keys').then((result) => { keys = result; error = '' }).catch((failure) => (error = failure.message)).finally(() => (loading = false))
  load()

  let adding = $state(false)
  let name = $state('')
  let access = $state<Access>('add')
  /** In hours, or zero for never. */
  let lasts = $state(90 * DAY)
  let limited = $state(false)
  let chosen = $state<string[]>([])
  // Another Wobbo links here, for a key to sync or import with: ?add-key=sync&for=todo.example.com
  const query = new URLSearchParams(location.search)
  const purpose = query.get('add-key')
  if (purpose === 'sync' || purpose === 'import') {
    const syncing = purpose === 'sync'
    const other = query.get('for')?.slice(0, 80) || 'another Wobbo'
    adding = true
    name = syncing ? `Sync with ${other}` : `Import to ${other}`
    access = syncing ? 'write' : 'read'
    // An import only needs it for a moment.
    lasts = syncing ? 0 : 1
    history.replaceState(history.state, '', location.pathname)
  }
  /** Only known right after creating it. */
  let token = $state('')
  let creating = $state(false)

  async function create(event: SubmitEvent) {
    event.preventDefault()
    if (limited && !chosen.length) return toast('Choose at least one project', { error: true })
    if (creating) return
    creating = true
    const created = await request<{ token: string }>('POST', '/me/keys', {
      name,
      access,
      project_ids: limited ? chosen : null,
      expires_at: lasts ? Date.now() + lasts * HOUR_MS : null,
    })
    creating = false
    if (!created) return
    token = created.token
    adding = limited = false
    name = ''
    chosen = []
    load()
  }
  async function remove(key: Key) {
    if (!(await askFirst({ title: `Delete the key ${quoted(key.name)}?`, text: 'Whatever uses it stops working.', button: 'Delete key', danger: true }))) return
    await request('DELETE', `/me/keys/${key.id}`)
    load()
  }

  const day = (at: number) => formatDate(localDate(at), store.today)
  const scope = ({ project_ids }: Key) =>
    project_ids ? project_ids.map((id) => project(id)?.name ?? 'Unknown project').join(', ') || 'Projects that are gone' : 'All projects'
  const expired = ({ expires_at }: Key) => expires_at !== null && expires_at < Date.now()

  let operations = $state<[string, string, Operation][]>([])
  fetch('/api/v1/openapi.json')
    .then((response) => response.json())
    .then(({ paths }: { paths: Record<string, Record<string, Operation>> }) => {
      operations = Object.entries(paths).flatMap(([path, methods]) =>
        Object.entries(methods).filter(([method]) => method !== 'parameters').map(([method, operation]): [string, string, Operation] => [method.toUpperCase(), path, operation]),
      )
    })
    .catch(() => {})
  const example = $derived(`curl ${location.origin}/api/v1/tasks \\
  -H "Authorization: Bearer ${token || '<key>'}" \\
  --json '{"content": "Water the plants tomorrow at 9:00 p2 @home"}'`)
</script>

<section>
  <h2><Icon name="key" />API keys</h2>
  <p class="muted">Let scripts and other apps work with your tasks. Give each its own key, with no more access than it needs.</p>
  {#if token}
    <div class="new">
      <strong>Copy your new key now, it won’t be shown again</strong>
      <CopyLink link={token} label="API key" />
    </div>
  {/if}
  {#if keys?.length}
    <ul>
      {#each keys as key (key.id)}
        <li {@attach givesFocusBack}>
          <div class="grow">
            <strong>{key.name}</strong>
            <p class="small muted">{ACCESS[key.access][0]} · {scope(key)}</p>
            <p class="small muted">
              {#if key.expires_at}<span class={{ expired: expired(key) }}>{expired(key) ? 'Expired' : 'Expires'} {Math.abs(key.expires_at - Date.now()) < DAY * HOUR_MS ? formatMoment(key.expires_at) : day(key.expires_at)}</span>{:else}Never expires{/if}
              · {key.last_used_at ? `Last used ${day(key.last_used_at)}` : 'Not used yet'}
            </p>
          </div>
          <button type="button" class="icon-btn" aria-label="Delete {key.name}" onclick={() => remove(key)}><Icon name="trash" size={17} /></button>
        </li>
      {/each}
    </ul>
  {:else if loading}<Loading small />{/if}
  {#if error}<p class="muted" role="alert">Your keys couldn’t be loaded: {error}</p>{/if}
  {#if adding}
    <form onsubmit={create} {@attach givesFocusBack}>
      <label class="stack">Name<input class="field" required maxlength="100" placeholder="What is it for?" bind:value={name} {@attach (element) => element.focus()} /></label>
      <fieldset>
        <legend>What it can do</legend>
        {#each Object.entries(ACCESS) as [value, [title, description]] (value)}
          <label class="option"><input type="radio" name="access" {value} bind:group={access} /><span>{title}<span class="small muted">{description}</span></span></label>
        {/each}
      </fieldset>
      <fieldset>
        <legend>Projects</legend>
        <label class="option"><input type="radio" name="scope" value={false} bind:group={limited} />All projects, also new ones</label>
        <label class="option"><input type="radio" name="scope" value={true} bind:group={limited} />Only these</label>
        {#if limited}
          <div class="projects">
            {#each activeProjects() as { id, name } (id)}<label class="option"><input type="checkbox" value={id} bind:group={chosen} />{name}</label>{/each}
          </div>
        {/if}
      </fieldset>
      <label class="stack">Expires
        <select class="field" bind:value={lasts}>
          <option value={0.5}>In 30 minutes</option><option value={1}>In an hour</option><option value={DAY}>In a day</option><option value={7 * DAY}>In 7 days</option><option value={30 * DAY}>In 30 days</option><option value={90 * DAY}>In 90 days</option><option value={365 * DAY}>In a year</option><option value={0}>Never</option>
        </select>
      </label>
      <div class="row buttons"><button class="btn primary" disabled={creating}>Create key</button><button type="button" class="btn" onclick={() => (adding = false)}>Cancel</button></div>
    </form>
  {:else}
    <button type="button" class="btn" onclick={() => { adding = true; token = '' }}><Icon name="plus" size={16} />New key</button>
  {/if}
</section>

<Webhooks />

<section>
  <h2><Icon name="list" />Reference</h2>
  <p class="muted">For example, to add a task to your inbox:</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre tabindex="0">{example}</pre>
  <p class="muted">Dates, times, repeats, priorities and labels in <code>content</code> are recognized, as when typing a task. Use <code>title</code> instead to keep the text exactly as it is.</p>
  {#if operations.length}
    <details>
      <summary>All {operations.length} requests</summary>
    <table>
      <thead><tr><th>Request</th><th>What it does</th><th>Access</th></tr></thead>
      <tbody>
        {#each operations as [method, path, operation] (method + path)}
          <tr><td><code><b>{method}</b> {path}</code></td><td>{operation.summary}</td><td class="muted">{operation['x-access']}</td></tr>
        {/each}
      </tbody>
    </table>
    </details>
  {/if}
  <p class="muted">All paths start with <code>/api/v1</code>. The <a href="/api/v1/openapi.json" target="_blank">OpenAPI specification</a> has every detail, and can be opened in most API tools.</p>
</section>

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { list-style: none; margin: 12px 0 0; padding: 0; }
  li { display: flex; align-items: center; gap: 10px; padding: 11px 0; border-bottom: 1px solid var(--line-soft); }
  .btn { margin-top: 14px; }
  .new { display: grid; gap: 8px; margin-top: 14px; padding: 13px 15px; border: 1px solid var(--accent); border-radius: 10px; }
  .expired { color: var(--danger); }
  form { display: grid; gap: 16px; max-width: 440px; margin-top: 16px; }
  fieldset { border: 0; margin: 0; padding: 0; display: grid; gap: 7px; }
  legend { padding: 0; margin-bottom: 7px; font-weight: 600; font-size: 14px; }
  .option { display: flex; align-items: baseline; gap: 9px; cursor: pointer; }
  .option .small { display: block; }
  .projects { display: grid; gap: 7px; max-height: 220px; overflow: auto; padding-left: 26px; }
  .buttons { gap: 8px; }
  .buttons .btn { margin: 0; }
  pre { margin: 10px 0 18px; padding: 12px 14px; border-radius: 9px; background: var(--bg-side); overflow-x: auto; font-size: 13px; }
  pre + p, details { margin-bottom: 14px; }
  summary { padding: 6px 0; font-weight: 600; cursor: pointer; }
  table { width: 100%; border-collapse: collapse; font-size: 14px; }
  th { text-align: left; font-size: 13px; color: var(--muted); }
  th, td { padding: 7px 12px 7px 0; border-bottom: 1px solid var(--line-soft); vertical-align: top; }
  code { font-size: 12.5px; overflow-wrap: anywhere; }
  @media (max-width: 760px) {
    thead { display: none; }
    tr { display: grid; grid-template-columns: 1fr auto; padding: 8px 0; border-bottom: 1px solid var(--line-soft); }
    td { padding: 0; border: 0; }
    td:first-child { grid-column: 1 / -1; }
  }
</style>
