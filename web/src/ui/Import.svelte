<script lang="ts">
  import { newId } from '../lib/actions'
  import { ApiError, api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { ImportError, readImport, type Import, type ImportProject } from '../lib/import'
  import { updateSettings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import { importing, synchronize } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import { finishStep } from './GettingStarted.svelte'
  import Icon from './Icon.svelte'
  import ImportAccount from './ImportAccount.svelte'
  import ImportGoogle from './ImportGoogle.svelte'
  import ImportWobbo from './ImportWobbo.svelte'
  import Modal from './Modal.svelte'
  import Finished from './Finished.svelte'
  import LabelPicker from './LabelPicker.svelte'
  import Loading from './Loading.svelte'

  /** The server takes this many tasks at once. */
  const MOST = 20_000
  /** More than anyone would read. */
  const MOST_PROBLEMS = 200

  let projects = $state.raw<ImportProject[]>([])
  let labels = $state.raw<Import['labels']>([])
  let templates = $state.raw<(Import['templates'][number] & { id: string })[]>([])
  let settings = $state.raw<Import['settings']>({})
  /** About files as a whole. */
  let unread = $state.raw<string[]>([])
  /** What importing would do to projects that are here already. */
  interface Known { id: string; at: number | null; own: boolean; new: boolean; added: number; completed: number; updated: number }
  let known = $state.raw<Record<string, Known>>({})
  let chosen = $state<Record<string, boolean>>({})
  let busy = $state(false)
  /** What was imported, once it's done. */
  let finished = $state('')
  let asking = $state<'account' | 'google' | 'wobbo'>()
  /** While importing: how many tasks there are to go through, and in the requests before this one. */
  let progress = $state<{ total: number; before: number }>()
  const done = $derived(progress ? Math.min(progress.before + importing.done, progress.total) : 0)
  /** Take over what changed in the other app since. */
  let updating = $state(false)
  let labeled = $state(false)
  /** What to add to all new tasks. */
  let newLabels = $state(['imported'])
  let input: HTMLInputElement

  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

  const extras = $derived([
    { id: 'labels', name: 'Colors and favorites of labels', about: count(labels.length, 'label'), shown: labels.length > 0 },
    { id: 'templates', name: 'Templates', about: count(templates.length, 'template'), shown: templates.length > 0 },
    { id: 'settings', name: 'Settings and your own look', about: 'replaces yours', shown: Object.keys(settings).length > 0 },
  ].filter(({ shown }) => shown))
  const found = $derived(projects.length + extras.length > 0)
  const selected = $derived(projects.filter(({ id }) => chosen[id]))
  /** What is here already isn't added again. */
  const changes = ({ id, tasks }: ImportProject) => (known[id] ? known[id].added + known[id].completed + (updating ? known[id].updated : 0) : tasks.length)
  const tasks = $derived(selected.reduce((sum, project) => sum + changes(project), 0))
  const updates = $derived(projects.reduce((sum, { id }) => sum + (known[id]?.own ? 0 : known[id]?.updated ?? 0), 0))
  const describe = ({ at, own, new: isNew, added, completed, updated }: Known) => {
    const why = isNew ? 'Some of this is in another project here' : at ? `Imported before, ${formatMoment(at)}` : own ? 'You already have this' : 'You seem to have this already'
    const what = [added && `adds ${count(added, 'task')} that ${added === 1 ? 'isn’t' : 'aren’t'} here`, completed && `completes ${count(completed, 'task')}`, updating && updated && `updates ${count(updated, 'task')}`].filter(Boolean)
    const all = what.length > 1 ? `${what.slice(0, -1).join(', ')} and ${what.at(-1)}` : what[0]
    return `${why}. ${all ? `Importing ${all}.` : 'There is nothing new.'}`
  }
  const problems = $derived([...unread, ...selected.flatMap((project) => project.problems)])

  /** Closing a dialog stops what it was doing. */
  let attempt = 0
  function stop() {
    attempt++
    asking = undefined
  }

  async function read() {
    busy = true
    const mine = ++attempt
    try {
      const all: Import = { projects: [], labels: [], templates: [], settings: {}, problems: [] }
      for (const file of input.files ?? []) {
        const next = await readImport(file.name, new Uint8Array(await file.arrayBuffer()), store.today, newId)
        all.projects.push(...next.projects)
        all.labels.push(...next.labels)
        all.templates.push(...next.templates)
        all.problems.push(...next.problems)
        Object.assign(all.settings, next.settings)
      }
      await show(all, mine)
      if (found) asking = undefined
    } catch (error) {
      if (mine === attempt) showError(error instanceof ImportError || error instanceof ApiError ? error : new Error("This file can’t be read"))
    }
    // Allow choosing the same file again.
    input.value = ''
    busy = false
  }

  /** Let someone choose from what was found. */
  async function show(all: Import, mine: number) {
    const useful = all.projects.filter((project) => project.tasks.length || (project.sections.length && !project.inbox) || project.key.startsWith('wobbo:') && !project.inbox)
    const before = mine === attempt ? await send(useful, true) : []
    if (mine !== attempt) return
    known = Object.fromEntries(before.map((project) => [project.id, project]))
    projects = useful
    // What someone chose here stays.
    labels = all.labels.filter(({ name }) => !store.labels.some((label) => label.name === name))
    const same = (a: Import['templates'][number], b: Import['templates'][number]) => a.name === b.name && JSON.stringify(a.data) === JSON.stringify(b.data)
    templates = all.templates.filter((template) => !store.templates.some((other) => same(template, other))).map((template) => ({ ...template, id: newId() }))
    settings = Object.fromEntries(Object.entries(all.settings).filter(([name, value]) => JSON.stringify(store.user?.settings?.[name as keyof typeof settings]) !== JSON.stringify(value)))
    unread = all.problems
    updating = false
    // Don't replace settings unless someone asks for it.
    const isNew = Object.keys(store.user?.settings ?? {}).every((name) => name === 'timezone')
    chosen = { ...Object.fromEntries(projects.map((project) => [project.id, !known[project.id] || (!known[project.id].own && changes(project) > 0)])), labels: true, templates: true, settings: isNew }
    if (!projects.length && !extras.length) toast('There are no tasks to import', { error: true })
  }

  /** From an account elsewhere. */
  async function showAccount(all: Import) {
    const mine = ++attempt
    try {
      await show(all, mine)
      if (mine === attempt) asking = undefined
    } catch (error) {
      if (mine === attempt) showError(error)
    }
  }

  /** Returns what is here already. The server recognizes when this is sent again after losing the connection. */
  async function send(projects: ImportProject[], preview: boolean): Promise<Known[]> {
    const batches: ImportProject[][] = [[]]
    for (const project of projects) {
      if ([...batches.at(-1)!, project].reduce((sum, { tasks }) => sum + tasks.length, 0) > MOST) batches.push([])
      batches.at(-1)!.push(project)
    }
    const results = []
    if (!preview) progress = { total: projects.reduce((sum, { tasks }) => sum + tasks.length, 0), before: 0 }
    for (const batch of batches.filter(({ length }) => length)) {
      const body = batch.map(({ problems, image, ...project }) => (preview ? project : { ...project, image }))
      const id = newId()
      if (!preview) Object.assign(importing, { id, done: 0 })
      results.push(await api<{ known: Known[] }>('POST', '/import', { projects: body, preview, update: updating, labels: labeled ? newLabels : [], progress: preview ? undefined : id }, undefined, 180_000))
      if (progress) progress.before += batch.reduce((sum, { tasks }) => sum + tasks.length, 0)
      importing.id = ''
      importing.done = 0
    }
    return results.flatMap(({ known }) => known)
  }

  async function run() {
    busy = true
    try {
      await send(selected, false)
      if (chosen.labels) for (const label of labels) await api('PUT', '/labels', label)
      if (chosen.templates) for (const { id, name, data } of templates) await api('PUT', `/templates/${id}`, { name, data })
      if (chosen.settings && Object.keys(settings).length) updateSettings(settings)
      finishStep('import')
      // Taking over the tasks changes what there still is to import.
      const result = tasks || !extras.length ? `${count(tasks, 'task')} imported` : 'Imported'
      clear()
      finished = result
      await synchronize()
    } catch (error) {
      showError(error)
    }
    busy = false
    progress = undefined
    Object.assign(importing, { id: '', done: 0 })
  }

  /** Projects with nothing else to import are only useful with this. */
  function toggleUpdates() {
    for (const { id } of projects) if (known[id] && !known[id].own && known[id].updated && !(known[id].added + known[id].completed)) chosen[id] = updating
  }

  function chooseAll(on: boolean) {
    for (const { id } of projects) chosen[id] = on
  }

  function clear() {
    projects = []
    labels = []
    templates = []
    settings = {}
    unread = []
  }
</script>

<input type="file" multiple accept=".zip,.csv,.tsv,.json,.ics,.txt,.md,.markdown" hidden aria-label="Files to import" bind:this={input} onchange={read} />
<div class="row buttons">
  <button type="button" class="btn" disabled={busy} onclick={() => input.click()}><Icon name="upload" size={16} />Choose files</button>
  <button type="button" class="btn" disabled={busy} onclick={() => (asking = 'wobbo')}><Icon name="download" size={16} />From another Wobbo…</button>
  <button type="button" class="btn" disabled={busy} onclick={() => (asking = 'account')}><Icon name="download" size={16} />From Todoist…</button>
  <button type="button" class="btn" disabled={busy} onclick={() => (asking = 'google')}><Icon name="download" size={16} />From Google Tasks…</button>
</div>
{#if busy && !found && !asking}<Loading small text="Reading your files…" />{/if}
{#if asking === 'account'}<ImportAccount onfound={async (all) => { if (asking) await showAccount(all) }} onclose={stop} />
{:else if asking === 'wobbo'}<ImportWobbo onfound={async (all) => { if (asking) await showAccount(all) }} onclose={stop} />
{:else if asking}<ImportGoogle {busy} onchoose={() => input.click()} onclose={stop} />{/if}
{#if found}
<Modal title="Choose what to import" width={560} onclose={(event) => (busy ? (event.target as HTMLDialogElement).showModal() : clear())}>
<div class="choices">
  {#if projects.length > 3}
    <div class="row all">
      <button type="button" class="btn" disabled={busy} onclick={() => chooseAll(true)}>Select all</button>
      <button type="button" class="btn" disabled={busy} onclick={() => chooseAll(false)}>Select none</button>
    </div>
  {/if}
  <div class="found">
    {#each projects as project (project.id)}
      <label>
        <input type="checkbox" bind:checked={chosen[project.id]} />
        <span class="grow name">
          <span class="truncate">{project.name}{#if project.inbox}<span class="muted">{' '}(to your inbox)</span>{/if}</span>
          {#if known[project.id]}<span class="small muted">{describe(known[project.id])}</span>{/if}
        </span>
        <span class="small muted">{known[project.id] ? (changes(project) ? `${changes(project)} of ${count(project.tasks.length, 'task')}` : 'Nothing new') : count(project.tasks.length, 'task')}</span>
      </label>
    {/each}
    {#each extras as { id, name, about } (id)}
      <label>
        <input type="checkbox" bind:checked={chosen[id]} />
        <span class="grow truncate">{name}</span>
        <span class="small muted">{about}</span>
      </label>
    {/each}
  </div>
  {#if problems.length}
    <details>
      <summary class="small">{count(problems.length, 'thing')} to know before you import</summary>
      <ul class="small muted">
        {#each problems.slice(0, MOST_PROBLEMS) as problem, index (index)}<li>{problem}</li>{/each}
        {#if problems.length > MOST_PROBLEMS}<li>And {problems.length - MOST_PROBLEMS} more</li>{/if}
      </ul>
    </details>
  {/if}
  {#if updates}
    <div class="row label">
      <label>
        <input type="checkbox" bind:checked={updating} onchange={toggleUpdates} disabled={busy} />
        <span>Also update tasks that are here already<span class="small muted about">{count(updates, 'task')} changed or moved in the other app. That replaces what you changed about the same thing here.</span></span>
      </label>
    </div>
  {/if}
  {#if projects.length}
    <div class="row label">
      <label><input type="checkbox" bind:checked={labeled} disabled={busy} />Add labels to all new tasks</label>
      {#if labeled}<fieldset class="grow" disabled={busy}><LabelPicker label="Labels for new tasks" bind:value={newLabels} /></fieldset>{/if}
    </div>
  {/if}
  {#if progress}
    <div class="progress">
      <!-- Without a value until the server tells something, and at the end while it saves everything. -->
      <progress aria-label="Importing" max={progress.total} value={done && done < progress.total ? done : undefined}></progress>
      <p class="small muted">{!done ? 'Sending your tasks…' : done < progress.total ? `${done} of ${count(progress.total, 'task')}` : 'Almost done…'}</p>
    </div>
  {/if}
  <div class="row buttons">
    <button type="button" class="btn primary" disabled={busy || (labeled && !newLabels.length) || !(selected.length || extras.some(({ id }) => chosen[id]))} onclick={run}>{busy ? 'Importing…' : tasks || !extras.length ? `Import ${count(tasks, 'task')}` : 'Import'}</button>
    <button type="button" class="btn" disabled={busy} onclick={clear}>Cancel</button>
  </div>
</div>
</Modal>
{:else if finished}
  <Modal title="Import" width={380} onclose={() => (finished = '')}>
    <Finished text={finished} />
    <div class="row done"><button type="button" class="btn primary" data-autofocus onclick={() => (finished = '')}>Done</button></div>
  </Modal>
{/if}

<style>
  .done { justify-content: center; padding: 0 18px 22px; }
  .choices { padding: 2px 18px 18px; }
  .found { margin-top: 12px; border: 1px solid var(--line); border-radius: 10px; max-height: 320px; overflow: auto; }
  label { display: flex; align-items: center; gap: 10px; padding: 9px 13px; cursor: pointer; }
  label + label { border-top: 1px solid var(--line-soft); }
  .btn { margin-top: 12px; }
  .name { min-width: 0; }
  .name > span { display: block; }
  .found > label > .small { flex: none; }
  details { margin-top: 12px; }
  summary { cursor: pointer; }
  ul { margin: 6px 0 0; padding-left: 20px; max-height: 240px; overflow: auto; overflow-wrap: anywhere; }
  li + li { margin-top: 4px; }
  .buttons { gap: 8px; flex-wrap: wrap; margin-top: 12px; }
  .buttons .btn { margin-top: 0; }
  .label { gap: 10px; flex-wrap: wrap; min-height: 42px; margin-top: 8px; }
  .label > label { padding: 0; }
  .label .about { display: block; margin-top: 2px; }
  fieldset { flex: 1 1 200px; min-width: 0; margin: 0; padding: 0; border: 0; }
  .all .btn { margin-top: 0; }
  .all { gap: 8px; }
  .progress { margin-top: 14px; }
  .progress p { margin: 4px 0 0; font-variant-numeric: tabular-nums; }
  progress { width: 100%; height: 8px; accent-color: var(--accent); }
</style>
