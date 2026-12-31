<script lang="ts">
  // Keeps projects up to date with an account at another app. Like the dialog to
  // import from there, this can name it.
  import { formatMoment } from '../lib/dates'
  import { api } from '../lib/api'
  import { TOKEN_PAGE } from '../lib/import-account'
  import { askFirst } from '../lib/question.svelte'
  import { project, store } from '../lib/store.svelte'
  import { connection, request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  type Direction = 'both' | 'here' | 'there'
  interface Status {
    account: string
    state: 'on' | 'paused' | 'held' | 'failed'
    problem: string | null
    /** What it wants to know about, when it's held. */
    asked: { deleted: number } | null
    /** The same for what would change there. */
    asked_there: { deleted: number } | null
    direction: Direction
    deletes_there: boolean
    new_there: boolean
    new_projects: boolean
    deletes: boolean
    synced_at: number | null
    projects: { id: string; name: string; included: boolean; project_id: string | null }[]
    log: { at: number; text: string }[]
  }
  interface Found {
    account: string
    projects: { id: string; name: string; inbox: boolean; tasks: number; new: number; project_id: string | null }[]
    /** Projects that aren't there yet. */
    here: { id: string; name: string; tasks: number }[]
  }

  let status = $state<Status | null>()
  let missing = $state(false)
  const refresh = () =>
    api<Status | null>('GET', '/me/sync').then(
      (latest) => {
        status = latest
        missing = false
      },
      () => (missing = true),
    )
  $effect(() => {
    // Whenever something changed, and to see that it's still going.
    void connection.loads
    void connection.online
    refresh()
  })
  $effect(() => {
    if (!status) return
    const timer = setInterval(() => document.hidden || refresh(), status.synced_at ? 10_000 : 2000)
    return () => clearInterval(timer)
  })
  /** Administrators can turn it off for everyone. */
  const off = $derived(store.server.account_sync === false)
  const included = $derived(status?.projects.filter((one) => one.included) ?? [])

  let step = $state<'key' | 'choose'>()
  let token = $state('')
  let busy = $state(false)
  let error = $state('')
  let found = $state.raw<Found>()
  let chosen = $state<string[]>([])
  let newProjects = $state(true)
  let deletes = $state(true)
  let direction = $state<Direction>('here')
  let chosenHere = $state<string[]>([])
  let deletesThere = $state(false)
  let newThere = $state(false)
  const fail = (problem: Error) => (error = problem.message)

  function open(next: typeof step) {
    step = next
    token = error = ''
    found = undefined
    if (next === 'choose') look()
  }
  async function look(event?: SubmitEvent) {
    event?.preventDefault()
    error = ''
    busy = true
    const result = await request<Found>('POST', '/me/sync/look', token.trim() ? { token: token.trim() } : {}, fail)
    busy = false
    if (!result || !step) return
    found = result
    const known = new Map(status?.projects.map((one) => [one.id, one.included]))
    chosen = result.projects.filter(({ id }) => (status ? known.get(id) : true)).map(({ id }) => id)
    newProjects = status?.new_projects ?? true
    deletes = status?.deletes ?? true
    direction = status?.direction ?? 'here'
    deletesThere = status?.deletes_there ?? false
    newThere = status?.new_there ?? false
    chosenHere = []
    step = 'choose'
  }
  async function save(event: SubmitEvent) {
    event.preventDefault()
    error = ''
    busy = true
    const choices = { projects: chosen, new_projects: newProjects && direction !== 'there', deletes, direction, deletes_there: deletesThere, new_there: newThere && direction !== 'here', here: direction === 'here' ? [] : chosenHere }
    const done = await request('PUT', '/me/sync', { ...(token.trim() && { token: token.trim() }), ...choices }, fail)
    busy = false
    if (!done) return
    step = undefined
    token = ''
    toast(status ? 'Changes saved' : 'Syncing started. The first time can take a minute')
    refresh()
  }
  async function control(action: 'pause' | 'resume' | 'now' | 'confirm' | 'keep') {
    if ((await request('PATCH', '/me/sync', { action })) && action === 'now') toast('Looking for changes…')
    refresh()
  }
  async function stop() {
    if (!(await askFirst({ title: 'Stop syncing?', text: 'All tasks stay, here and there. Wobbo forgets the key of your account.', button: 'Stop syncing', danger: true }))) return
    if (await request('DELETE', '/me/sync')) toast('Syncing stopped')
    refresh()
  }
  const DIRECTIONS: [Direction, string, string][] = [
    ['both', 'Both ways', 'What changes on one side also changes on the other'],
    ['here', 'From Todoist to Wobbo', 'Nothing changes in Todoist'],
    ['there', 'From Wobbo to Todoist', 'Nothing changes in Wobbo'],
  ]
  const CONFLICTS = {
    both: 'If the same thing changes on both sides, Todoist wins.',
    here: 'What you change here stays until the same thing changes in Todoist.',
    there: '',
  }
  const count = (tasks: number) => (tasks === 1 ? '1 task' : `${tasks} tasks`)
  const STATES = { on: 'In sync', paused: 'Paused', held: 'Waiting for you', failed: 'Stopped' }
</script>

{#if !off || status}
  <section aria-labelledby="sync">
    <h2 id="sync"><Icon name="repeat" />Keep in sync</h2>
    <p class="muted">Keep Wobbo and another account the same, both ways or only one. While you use Wobbo, changes take a few seconds.</p>
    {#if status}
      <div class="card">
        <div class="row">
          <div class="grow">
            <strong>{off ? 'Turned off' : status.state === 'on' && status.problem ? 'Trying again soon' : status.state === 'on' && !status.synced_at ? 'Getting everything…' : STATES[status.state]}</strong>
            <span class="muted small about">{DIRECTIONS.find(([id]) => id === status?.direction)?.[1]} · {status.account}{status.synced_at ? ` · checked ${formatMoment(status.synced_at)}` : ''}</span>
          </div>
          {#if off}{:else if status.state === 'on'}<button type="button" class="btn" onclick={() => control('now')}>Sync now</button>
          {:else if status.state === 'paused'}<button type="button" class="btn primary" onclick={() => control('resume')}>Resume</button>{/if}
        </div>
        {#if off}<p class="problem" role="status">An administrator turned off syncing on this server. All tasks stay, here and there. It goes on when it’s turned on again.</p>
        {:else if status.problem}
          <p class={['problem', { muted: status.state === 'on' }]} role="status">{status.problem}</p>
          {#if status.state === 'held'}
            <div class="row buttons">
              <button type="button" class="btn" onclick={() => control('confirm')}>Yes, do the same {status.asked_there ? 'there' : 'here'}</button>
              {#if (status.asked_there ?? status.asked)?.deleted}<button type="button" class="btn" onclick={() => control('keep')}>Keep them, and never delete {status.asked_there ? 'there' : 'here'}</button>{/if}
              <button type="button" class="btn" onclick={() => control('pause')}>Pause</button>
            </div>
          {:else if status.state === 'failed'}<button type="button" class="btn primary" onclick={() => open('key')}>Enter a new key</button>{/if}
        {/if}
        <p class="small muted">
          {#each included as one, index (one.id)}{index ? ', ' : ''}{#if project(one.project_id ?? '')}<a class="link" href="/project/{one.project_id}">{one.name}</a>{:else}{one.name}{/if}{:else}No projects chosen{/each}{#if status.new_projects || status.new_there}, and new projects{status.new_projects && status.new_there ? '' : status.new_there ? ' in Wobbo' : ' in Todoist'}{/if}
        </p>
        <div class="row buttons">
          {#if !off && status.state !== 'failed'}<button type="button" class="btn" onclick={() => open('choose')}>Change…</button>{/if}
          {#if !off && status.state === 'on'}<button type="button" class="btn" onclick={() => control('pause')}>Pause</button>{/if}
          <button type="button" class="btn" onclick={stop}>Stop syncing…</button>
        </div>
        {#if status.log.length}
          <details>
            <summary class="small">Recent changes</summary>
            <ul class="small">
              {#each status.log as { at, text } (`${at}${text}`)}<li><time class="muted" datetime={new Date(at).toISOString()}>{formatMoment(at)}</time><span>{text}</span></li>{/each}
            </ul>
          </details>
        {/if}
      </div>
    {:else if missing}<p class="small muted">Not available right now.</p>
    {:else if status === null}<button type="button" class="btn" onclick={() => open('key')}>Sync Todoist…</button>{/if}
  </section>
{/if}

{#if step}
  <Modal title="Sync with Todoist" onclose={() => { step = undefined; token = '' }}>
    {#if step === 'key'}
      <form onsubmit={look}>
        <ol>
          <li><a class="link" href={TOKEN_PAGE} target="_blank" rel="noopener noreferrer">Open the page with your API token</a>, sign in there and copy it.</li>
          <li>
            <label for="sync-token">Paste it here:</label>
            <input id="sync-token" class="field" type="password" required autocomplete="off" spellcheck="false" data-1p-ignore data-lpignore="true" bind:value={token} disabled={busy} />
          </li>
        </ol>
        <p class="small muted">Unlike with an import, this server keeps the token to look for changes. It’s stored encrypted, never shown again, and forgotten when you stop. It gives full access to your account there, so only do this on a server that you trust.</p>
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="row end">
          <button type="button" class="btn" onclick={() => (step = undefined)}>Cancel</button>
          <button class="btn primary" disabled={busy || !token.trim()}>{busy ? 'Loading…' : 'Continue'}</button>
        </div>
      </form>
    {:else}
      <form onsubmit={save}>
        {#if found}
          <p class="small muted">Account: {found.account}</p>
          <fieldset disabled={busy}>
            <legend>Direction</legend>
            {#each DIRECTIONS as [id, name, about] (id)}
              <label class="option"><input type="radio" name="direction" value={id} bind:group={direction} /><span class="grow">{name}<span class="small muted under">{about}</span></span></label>
            {/each}
          </fieldset>
          <fieldset disabled={busy}>
            <legend>What to sync</legend>
            {#each found.projects as { id, name, inbox, tasks, new: more } (id)}
              <label class="option">
                <input type="checkbox" value={id} bind:group={chosen} />
                <span class="grow">{name}{#if inbox}<span class="small muted beside">goes to your inbox</span>{/if}</span>
                <span class="small muted">{count(tasks)}{#if more < tasks}, {tasks - more} here already{/if}</span>
              </label>
            {/each}
            {#if direction !== 'there'}<label class="option"><input type="checkbox" bind:checked={newProjects} /><span class="grow">Also projects that I add in Todoist later</span></label>{/if}
          </fieldset>
          {#if direction !== 'here'}
            <fieldset disabled={busy}>
              <legend>Add to Todoist</legend>
              {#each found.here as { id, name, tasks } (id)}
                <label class="option"><input type="checkbox" value={id} bind:group={chosenHere} /><span class="grow">{name}</span><span class="small muted">{count(tasks)}</span></label>
              {/each}
              <label class="option"><input type="checkbox" bind:checked={newThere} /><span class="grow">Projects that I add in Wobbo later</span></label>
            </fieldset>
          {/if}
          <fieldset disabled={busy}>
            <legend>Deleted tasks</legend>
            {#if direction !== 'there'}<label class="option"><input type="checkbox" bind:checked={deletes} /><span class="grow">Deleted in Todoist: move to the trash here</span></label>{/if}
            {#if direction !== 'here'}<label class="option"><input type="checkbox" bind:checked={deletesThere} /><span class="grow">Deleted here: delete in Todoist too<span class="small muted under">After 10 minutes. Todoist can’t undo this</span></span></label>{/if}
          </fieldset>
          <p class="small muted">{CONFLICTS[direction]} Only open tasks are added. If a lot would be deleted or changed at once, Wobbo asks you first.</p>
        {:else if !error}<p class="muted" role="status">Looking at your account…</p>{/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="row end">
          <button type="button" class="btn" onclick={() => (step = undefined)}>Cancel</button>
          <button class="btn primary" disabled={busy || !found || (!chosen.length && !(newProjects && direction !== 'there') && !((chosenHere.length || newThere) && direction !== 'here'))}>{status ? 'Save' : 'Start syncing'}</button>
        </div>
      </form>
    {/if}
  </Modal>
{/if}

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { flex: none; color: var(--accent); }
  .card { display: grid; gap: 12px; padding: 14px 16px; border: 1px solid var(--line); border-radius: 12px; }
  .card p { margin: 0; overflow-wrap: anywhere; }
  .card .btn { justify-self: start; }
  strong { display: block; font-weight: 500; }
  .about { overflow-wrap: anywhere; }
  .beside { margin-left: 6px; }
  h2 + p { margin-bottom: 12px; }
  .problem:not(.muted) { color: var(--danger, #c0392b); }
  .buttons { flex-wrap: wrap; gap: 8px; }
  summary { cursor: pointer; }
  ul { display: grid; gap: 8px; margin: 10px 0 0; padding: 0; list-style: none; max-height: 260px; overflow-y: auto; }
  li { overflow-wrap: anywhere; }
  ul li { display: grid; white-space: pre-line; }
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  form p { margin: 0; }
  ol { display: grid; gap: 10px; margin: 0; padding-left: 20px; }
  .field { width: 100%; margin-top: 6px; }
  fieldset { border: 0; margin: 0; padding: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 4px; font-weight: 500; }
  .option { display: flex; align-items: center; gap: 10px; min-height: 40px; }
  .option .grow { min-width: 0; overflow-wrap: anywhere; }
  .under { display: block; }
  .option:has(.under) { padding: 5px 0; }
  .end { justify-content: flex-end; align-items: center; }
</style>
