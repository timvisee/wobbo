<script lang="ts">
  // Keeps projects up to date with an account at another app. Like the dialog to
  // import from there, this can name it.
  import { formatMoment } from '../lib/dates'
  import { api } from '../lib/api'
  import { TOKEN_PAGE } from '../lib/import-account'
  import { askFirst } from '../lib/question.svelte'
  import { membersOf, project, store } from '../lib/store.svelte'
  import { connection, request, synchronize } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import DoubleBanner from './DoubleBanner.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import Modal from './Modal.svelte'
  import OtherWobbo, { host, type Checked } from './OtherWobbo.svelte'

  type Direction = 'both' | 'here' | 'there'
  interface Person {
    id: string
    name: string
    email: string | null
    user_id: string | null
    /** Projects here that they are in there. */
    projects: string[]
    /** Someone with the same email address. */
    suggested: string | null
  }
  interface Status {
    account: string
    /** Of another Wobbo. */
    address: string | null
    people: Person[]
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
    /** When it tries again after a problem. */
    next_at: number
    projects: { id: string; name: string; included: boolean; project_id: string | null }[]
    log: { at: number; text: string }[]
  }
  interface Found {
    account: string
    address: string | null
    /** Whether the key can change something. */
    can_write: boolean
    projects: { id: string; name: string; inbox: boolean; tasks: number; new: number; project_id: string | null; /** Who has it here already. */ shared_by: string | null; /** Whether the user joins them. */ joins: boolean; /** Who has the same as one of the user. */ twice: string | null }[]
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
    const timer = setInterval(() => document.hidden || refresh(), status.synced_at && step !== 'merge' ? 10_000 : 2000)
    return () => clearInterval(timer)
  })
  /** Administrators can turn it off for everyone. */
  const off = $derived(store.server.account_sync === false)
  const included = $derived(status?.projects.filter((one) => one.included) ?? [])

  /** Merging comes last, for who has something twice. */
  let step = $state<'key' | 'choose' | 'merge'>()
  /** What the other side is. */
  let kind = $state<'todoist' | 'wobbo'>('todoist')
  let address = $state('')
  /** The other Wobbo, once it answered. */
  let checked = $state.raw<Checked>()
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

  const nameOf = (address?: string | null) => (address ? host(address) : 'Todoist')
  const there = $derived(kind === 'todoist' ? 'Todoist' : nameOf(found?.address ?? address) || 'there')
  const retrieving = $derived(`Retrieving details from ${there === 'there' ? 'the other Wobbo' : there}…`)
  const key = () => (token.trim() ? { token: token.trim(), ...(kind === 'wobbo' && { address: address.trim() }) } : {})

  /** Another dialog may be open by the time that there is an answer. */
  let opened = 0
  function open(next: typeof step, what: typeof kind = status?.address ? 'wobbo' : 'todoist') {
    opened++
    busy = false
    step = next
    kind = what
    address = status?.address ?? ''
    token = error = ''
    found = undefined
    checked = status?.address ? { address: status.address, name: null } : undefined
    if (next === 'choose') look()
  }
  /** Find the other Wobbo first, so there is a link to the right page for a key. */
  async function check() {
    error = ''
    busy = true
    const mine = opened
    const result = await request<Checked>('POST', '/me/sync/check', { address: address.trim() }, (problem) => { if (mine === opened) fail(problem) })
    if (mine !== opened) return
    busy = false
    if (!result) error ||= 'There’s no connection with the server right now'
    if (!result || !step) return
    checked = result
    address = result.address
  }
  async function look(event?: SubmitEvent) {
    event?.preventDefault()
    if (kind === 'wobbo' && step === 'key' && !checked) return check()
    error = ''
    busy = true
    const mine = opened
    const result = await request<Found>('POST', '/me/sync/look', key(), (problem) => { if (mine === opened) fail(problem) })
    if (mine !== opened) return
    busy = false
    // Without a connection nothing told why.
    if (!result) error ||= 'There’s no connection with the server right now'
    if (!result || !step) return
    found = result
    const known = new Map(status?.projects.map((one) => [one.id, one.included]))
    chosen = result.projects.filter(({ id }) => (status ? known.get(id) : true)).map(({ id }) => id)
    newProjects = status?.new_projects ?? true
    deletes = status?.deletes ?? true
    direction = result.can_write ? (status?.direction ?? 'here') : 'here'
    deletesThere = status?.deletes_there ?? false
    newThere = status?.new_there ?? false
    chosenHere = []
    step = 'choose'
  }
  async function save(event: SubmitEvent) {
    event.preventDefault()
    error = ''
    busy = true
    const last = status?.synced_at ?? null
    const choices = { projects: chosen, new_projects: newProjects && direction !== 'there', deletes, direction, deletes_there: deletesThere, new_there: newThere && direction !== 'here', here: direction === 'here' ? [] : chosenHere }
    const done = await request('PUT', '/me/sync', { ...key(), ...choices }, fail)
    busy = false
    if (!done) return
    token = ''
    if (found?.projects.some(({ id, twice }) => twice && chosen.includes(id))) {
      // From before saving, as a quick sync may be done already.
      before = last
      ready = asked = false
      step = 'merge'
      return refresh()
    }
    step = undefined
    toast(status ? 'Changes saved' : 'Syncing started. The first time can take a minute')
    refresh()
  }
  /** When it was last synced before this, to know when everything is here. */
  let before: number | null = null
  let ready = $state(false)
  let asked = false
  const doubles = $derived(store.doubles ?? [])
  $effect(() => {
    if (step !== 'merge' || ready || asked || !status) return
    if (status.synced_at === before && status.state === 'on' && !status.problem) return
    // That tells what is here twice. Only once, as the status is loaded again after it.
    asked = true
    void synchronize().then(() => (ready = true))
  })
  $effect(() => {
    // Everything is merged or kept.
    if (step === 'merge' && ready && !doubles.length) step = undefined
  })
  async function control(action: 'pause' | 'resume' | 'now' | 'confirm' | 'keep') {
    if ((await request('PATCH', '/me/sync', { action })) && action === 'now') toast('Looking for changes…')
    refresh()
  }
  async function stop() {
    if (!(await askFirst({ title: 'Stop syncing?', text: 'All tasks stay, here and there. Wobbo forgets the key of your account.', button: 'Stop syncing', danger: true }))) return
    if (await request('DELETE', '/me/sync')) toast('Syncing stopped')
    refresh()
  }
  async function link(person: Person, user_id: string | null, field?: HTMLSelectElement) {
    if (await request('PUT', '/me/sync/people', { id: person.id, user_id })) toast(user_id ? `Tasks of ${person.name} are now for the same person on both sides` : `${person.name} isn’t linked anymore`)
    else if (field) field.value = person.user_id ?? ''
    refresh()
  }
  /** Who is in the same projects here. */
  const candidates = (person: Person) => {
    const taken = new Set(status?.people.filter(({ id }) => id !== person.id).map(({ user_id }) => user_id))
    const all = new Map(person.projects.flatMap((id) => membersOf(id)).map((member) => [member.id, member]))
    return [...all.values()].filter(({ id }) => id !== store.user?.id && !taken.has(id))
  }
  const directions = (there: string, wobbo: boolean): [Direction, string, string][] => [
    ['both', 'Both ways', 'What changes on one side also changes on the other'],
    ['here', wobbo ? `From ${there} to here` : `From ${there} to Wobbo`, `Nothing changes ${wobbo ? 'at' : 'in'} ${there}`],
    ['there', wobbo ? `From here to ${there}` : `From Wobbo to ${there}`, wobbo ? 'Nothing changes here' : 'Nothing changes in Wobbo'],
  ]
  const at = $derived(kind === 'todoist' ? 'in' : 'at')
  const conflicts = $derived({
    both: `If the same thing changes on both sides, ${there} wins.`,
    here: `What you change here stays until the same thing changes ${at} ${there}.`,
    there: '',
  })
  const count = (tasks: number) => (tasks === 1 ? '1 task' : `${tasks} tasks`)
  function soon(at: number): string {
    const minutes = Math.round((at - Date.now()) / 60_000)
    return minutes < 1 ? 'soon' : `in about ${minutes === 1 ? 'a minute' : `${minutes} minutes`}`
  }
  const STATES = { on: 'In sync', paused: 'Paused', held: 'Waiting for you', failed: 'Stopped' }
</script>

{#if !off || status}
  <section aria-labelledby="sync">
    <h2 id="sync"><Icon name="repeat" />Keep in sync</h2>
    <p class="muted">Keep Wobbo and another account the same, both ways or only one. While you use Wobbo, changes take a few seconds.</p>
    {#each doubles as double (double.project_id + double.other_id)}<DoubleBanner {double} />{/each}
    {#if status}
      <div class="card">
        <div class="row">
          <div class="grow">
            <strong class="waits" aria-busy={!off && status.state === 'on' && !status.synced_at && !status.problem}>{off ? 'Turned off' : status.state === 'on' && status.problem ? 'Waiting to sync' : status.state === 'on' && !status.synced_at ? 'Getting everything…' : STATES[status.state]}</strong>
            <span class="muted small about">{directions(nameOf(status.address), !!status.address).find(([id]) => id === status?.direction)?.[1]} · {status.account}{status.address ? ` at ${host(status.address)}` : ''}{status.synced_at ? ` · checked ${formatMoment(status.synced_at)}` : ''}</span>
          </div>
          {#if off}{:else if status.state === 'on'}<button type="button" class="btn" onclick={() => control('now')}>Sync now</button>
          {:else if status.state === 'paused'}<button type="button" class="btn primary" onclick={() => control('resume')}>Resume</button>{/if}
        </div>
        {#if off}<p class="problem" role="status">An administrator turned off syncing on this server. All tasks stay, here and there. It goes on when it’s turned on again.</p>
        {:else if status.problem}
          <p class={['problem', { muted: status.state === 'on' }]} role="status">{status.problem}{status.problem.endsWith('.') ? '' : '.'}{#if status.state === 'on'}{' '}Trying again {soon(status.next_at)}.{/if}</p>
          {#if status.state === 'held'}
            <div class="row buttons">
              <button type="button" class="btn" onclick={() => control('confirm')}>Yes, do the same {status.asked_there ? 'there' : 'here'}</button>
              {#if (status.asked_there ?? status.asked)?.deleted}<button type="button" class="btn" onclick={() => control('keep')}>Keep them, and never delete {status.asked_there ? 'there' : 'here'}</button>{/if}
              <button type="button" class="btn" onclick={() => control('pause')}>Pause</button>
            </div>
          {:else if status.state === 'failed'}<button type="button" class="btn primary" onclick={() => open('key')}>Enter a new key</button>{/if}
        {/if}
        <p class="small muted">
          {#each included as one, index (one.id)}{index ? ', ' : ''}{#if project(one.project_id ?? '')}<a class="link" href="/project/{one.project_id}">{one.name}</a>{:else}{one.name}{/if}{:else}No projects chosen{/each}{#if status.new_projects || status.new_there}, and new projects{status.new_projects && status.new_there ? '' : status.new_there ? ' from here' : ` from ${nameOf(status.address)}`}{/if}
        </p>
        <div class="row buttons">
          {#if !off && status.state !== 'failed'}<button type="button" class="btn" onclick={() => open('choose')}>Change…</button>{/if}
          {#if !off && status.state === 'on'}<button type="button" class="btn" onclick={() => control('pause')}>Pause</button>{/if}
          <button type="button" class="btn" onclick={stop}>Stop syncing…</button>
        </div>
        {#if status.people.length}
          <details open={status.people.some((person) => !person.user_id && person.suggested)}>
            <summary class="small">People</summary>
            <p class="small muted">Tasks are for the same person on both sides. People with the same email address are linked by themselves, and you can change that here.</p>
            <ul class="small people">
              {#each status.people as person (person.id)}
                {const all = $derived(candidates(person))}
                <li>
                  <span class="grow">{person.name}{#if person.email && person.email !== person.name}<span class="muted under">{person.email}</span>{/if}</span>
                  {#if all.length}
                    {#if !person.user_id && person.suggested}<button type="button" class="btn" onclick={() => link(person, person.suggested)}>Link to {all.find(({ id }) => id === person.suggested)?.name ?? 'the same address'}</button>{/if}
                    <select class="field" aria-label="Who {person.name} is here" value={person.user_id ?? ''} onchange={(event) => link(person, event.currentTarget.value || null, event.currentTarget)}>
                      <option value="">Not linked</option>
                      {#each all as { id, name } (id)}<option value={id}>{name}</option>{/each}
                    </select>
                  {:else if person.projects.length}<span class="muted">Not here yet. <a class="link" href="/project/{person.projects[0]}">Share {project(person.projects[0])?.name ?? 'the project'}</a> with them first</span>{/if}
                </li>
              {/each}
            </ul>
          </details>
        {/if}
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
    {:else if status === null}
      <div class="row buttons">
        <button type="button" class="btn" onclick={() => open('key', 'wobbo')}>Sync another Wobbo…</button>
        <button type="button" class="btn" onclick={() => open('key', 'todoist')}>Sync Todoist…</button>
      </div>
    {:else}<Loading small />
    {/if}
  </section>
{/if}

{#if step}
  <Modal title={step === 'merge' ? 'You have this twice' : kind === 'todoist' ? 'Sync with Todoist' : 'Sync with another Wobbo'} onclose={() => { step = undefined; token = '' }}>
    {#if step === 'key'}
      <form onsubmit={look}>
        {#if kind === 'wobbo'}
          <p>For projects on another server, such as one at work or of a friend.</p>
          <OtherWobbo purpose="sync" bind:address bind:checked bind:token bind:error {busy}>
            <p class="small muted">With <em>Read and write</em> it can sync both ways. Choose <em>Only these</em> to share no more than some projects.</p>
          </OtherWobbo>
          {#if checked}<p class="small muted">This server keeps the key to look for changes. It’s stored encrypted, never shown again, and forgotten when you stop.</p>{/if}
        {:else}
        <ol>
          <li><a class="link" href={TOKEN_PAGE} target="_blank" rel="noopener noreferrer">Open the page with your API token</a>, sign in there and copy it.</li>
          <li>
            <label for="sync-token">Paste it here:</label>
            <input id="sync-token" class="field" type="password" required autocomplete="off" spellcheck="false" data-1p-ignore data-lpignore="true" bind:value={token} disabled={busy} />
          </li>
        </ol>
        <p class="small muted">Unlike with an import, this server keeps the token to look for changes. It’s stored encrypted, never shown again, and forgotten when you stop. It gives full access to your account there, so only do this on a server that you trust.</p>
        {/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        {#if busy && (kind === 'todoist' || checked)}<Loading small text={retrieving} />{/if}
        <div class="row end">
          <button type="button" class="btn" onclick={() => (step = undefined)}>Cancel</button>
          {#if kind === 'todoist' || checked}<button class="btn primary" disabled={busy || !token.trim()}>Continue</button>{/if}
        </div>
      </form>
    {:else if step === 'merge'}
      <div class="merge">
        {#if ready}
          <p>You share {doubles.length === 1 ? 'this project' : 'these projects'} {at} {there}, and {doubles.length === 1 ? 'it is' : 'they are'} here more than once. Merge {doubles.length === 1 ? 'it' : 'them'}, so you don’t see every task twice.</p>
          {#each doubles as double (double.project_id + double.other_id)}<DoubleBanner {double} stay />{/each}
        {:else}<Loading text="Getting everything from {there}…" />{/if}
        <div class="row end"><button type="button" class="btn" onclick={() => (step = undefined)}>Later</button></div>
      </div>
    {:else}
      <form onsubmit={save}>
        {#if found}
          <p class="small muted">Account: {found.account}{found.address ? ` at ${host(found.address)}` : ''}</p>
          <fieldset disabled={busy}>
            <legend>Direction</legend>
            {#each directions(there, kind === 'wobbo') as [id, name, about] (id)}
              <label class="option"><input type="radio" name="direction" value={id} bind:group={direction} disabled={id !== 'here' && !found.can_write} /><span class="grow">{name}<span class="small muted under">{id !== 'here' && !found.can_write ? 'Needs a key that can write' : about}</span></span></label>
            {/each}
          </fieldset>
          <fieldset disabled={busy}>
            <legend>What to sync</legend>
            {#each found.projects as { id, name, inbox, tasks, new: more, shared_by, joins, twice } (id)}
              <label class="option">
                <input type="checkbox" value={id} bind:group={chosen} />
                <span class="grow">{name}{#if inbox}<span class="small muted beside">goes to your inbox</span>{/if}{#if shared_by && direction !== 'there'}<span class="small muted under">{joins ? `You’ll share this with ${shared_by} here too` : `${shared_by} has this here too. Ask them to share it, or you get one of your own`}</span>{:else if twice}<span class="small muted under">{twice} has this here too. You can merge them in the next step</span>{/if}</span>
                <span class="small muted">{count(tasks)}{#if more < tasks}, {tasks - more} here already{/if}</span>
              </label>
            {/each}
            {#if direction !== 'there'}<label class="option"><input type="checkbox" bind:checked={newProjects} /><span class="grow">Also projects that I add {at} {there} later</span></label>{/if}
          </fieldset>
          {#if direction !== 'here'}
            <fieldset disabled={busy}>
              <legend>Add to {there}</legend>
              {#each found.here as { id, name, tasks } (id)}
                <label class="option"><input type="checkbox" value={id} bind:group={chosenHere} /><span class="grow">{name}</span><span class="small muted">{count(tasks)}</span></label>
              {/each}
              <label class="option"><input type="checkbox" bind:checked={newThere} /><span class="grow">Projects that I add {kind === 'wobbo' ? 'here' : 'in Wobbo'} later</span></label>
            </fieldset>
          {/if}
          <fieldset disabled={busy}>
            <legend>Deleted tasks</legend>
            {#if direction !== 'there'}<label class="option"><input type="checkbox" bind:checked={deletes} /><span class="grow">Deleted {at} {there}: move to the trash here</span></label>{/if}
            {#if direction !== 'here'}<label class="option"><input type="checkbox" bind:checked={deletesThere} /><span class="grow">Deleted here: delete {at} {there} too<span class="small muted under">After 10 minutes. {kind === 'todoist' ? 'Todoist can’t undo this' : 'It goes to the trash there'}</span></span></label>{/if}
          </fieldset>
          <p class="small muted">{conflicts[direction]} Only open tasks are added. If a lot would be deleted or changed at once, Wobbo asks you first.</p>
        {:else if busy}<Loading text={retrieving} />{/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="row end">
          <button type="button" class="btn" onclick={() => (step = undefined)}>Cancel</button>
          {#if found}<button class="btn primary" aria-busy={busy} disabled={busy || (!chosen.length && !(newProjects && direction !== 'there') && !((chosenHere.length || newThere) && direction !== 'here'))}>{status ? 'Save' : 'Start syncing'}</button>
          {:else if !busy}<button type="button" class="btn primary" onclick={() => look()}>Try again</button>{/if}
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
  ul:not(.people) li { display: grid; white-space: pre-line; }
  .people li { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; }
  .people .grow { flex: 1 1 140px; min-width: 0; }
  .people .field { width: auto; max-width: 100%; margin: 0; }
  details p { margin-top: 8px; }
  form, .merge { display: grid; gap: 14px; padding: 6px 18px 18px; }
  form p, .merge p { margin: 0; }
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
