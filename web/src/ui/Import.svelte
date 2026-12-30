<script lang="ts">
  import { newId } from '../lib/actions'
  import { ApiError, api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { ImportError, readImport, type Import, type ImportProject } from '../lib/import'
  import { updateSettings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import { synchronize } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import { finishStep } from './GettingStarted.svelte'
  import Icon from './Icon.svelte'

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
  /** Why a project may be here already. */
  let known = $state.raw<Record<string, string>>({})
  let chosen = $state<Record<string, boolean>>({})
  let busy = $state(false)
  let input: HTMLInputElement

  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

  const extras = $derived([
    { id: 'labels', name: 'Colors and favorites of labels', about: count(labels.length, 'label'), shown: labels.length > 0 },
    { id: 'templates', name: 'Templates', about: count(templates.length, 'template'), shown: templates.length > 0 },
    { id: 'settings', name: 'Settings and your own look', about: 'replaces yours', shown: Object.keys(settings).length > 0 },
  ].filter(({ shown }) => shown))
  const found = $derived(projects.length + extras.length > 0)
  const selected = $derived(projects.filter(({ id }) => chosen[id]))
  const tasks = $derived(selected.reduce((sum, project) => sum + project.tasks.length, 0))
  const problems = $derived([...unread, ...selected.flatMap((project) => project.problems)])

  async function read() {
    busy = true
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
      const useful = all.projects.filter((project) => project.tasks.length || (project.sections.length && !project.inbox) || project.key.startsWith('wobbo:') && !project.inbox)
      known = await findKnown(useful)
      projects = useful
      // What someone chose here stays.
      labels = all.labels.filter(({ name }) => !store.labels.some((label) => label.name === name))
      const same = (a: Import['templates'][number], b: Import['templates'][number]) => a.name === b.name && JSON.stringify(a.data) === JSON.stringify(b.data)
      templates = all.templates.filter((template) => !store.templates.some((other) => same(template, other))).map((template) => ({ ...template, id: newId() }))
      settings = Object.fromEntries(Object.entries(all.settings).filter(([name, value]) => JSON.stringify(store.user?.settings?.[name as keyof typeof settings]) !== JSON.stringify(value)))
      unread = all.problems
      // Don't add things twice, or replace settings, unless someone asks for it.
      const isNew = Object.keys(store.user?.settings ?? {}).every((name) => name === 'timezone')
      chosen = { ...Object.fromEntries(projects.map(({ id }) => [id, !known[id]])), labels: true, templates: true, settings: isNew }
      if (!projects.length && !extras.length) toast('There are no tasks in this file', { error: true })
    } catch (error) {
      showError(error instanceof ImportError || error instanceof ApiError ? error : new Error("This file can't be read"))
    }
    // Allow choosing the same file again.
    input.value = ''
    busy = false
  }

  /** Find what was imported before, or comes from this very server. */
  async function findKnown(projects: ImportProject[]) {
    const before = await api<Record<string, number>>('POST', '/import/known', { keys: projects.map(({ key }) => key) })
    const reasons: Record<string, string> = {}
    for (const { id, key } of projects) {
      if (before[key]) reasons[id] = `You imported this before, ${formatMoment(before[key])}`
      else if (store.projects.some((project) => key === `wobbo:${project.id}`)) reasons[id] = 'You already have this'
    }
    return reasons
  }

  async function run() {
    busy = true
    try {
      // The server recognizes when this is sent again after losing the connection.
      let batch: ImportProject[] = []
      const send = async () => {
        if (batch.length) await api('POST', '/import', { projects: batch.map(({ problems, ...project }) => project) }, undefined, 180_000)
        batch = []
      }
      for (const project of selected) {
        if ([...batch, project].reduce((sum, { tasks }) => sum + tasks.length, 0) > MOST) await send()
        batch.push(project)
      }
      await send()
      if (chosen.labels) for (const label of labels) await api('PUT', '/labels', label)
      if (chosen.templates) for (const { id, name, data } of templates) await api('PUT', `/templates/${id}`, { name, data })
      if (chosen.settings && Object.keys(settings).length) updateSettings(settings)
      finishStep('import')
      toast(tasks || !extras.length ? `${count(tasks, 'task')} imported` : 'Imported')
      clear()
      await synchronize()
    } catch (error) {
      showError(error)
    }
    busy = false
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
{#if !found}
  <button type="button" class="btn" disabled={busy} onclick={() => input.click()}><Icon name="upload" size={16} />Choose files</button>
{:else}
  <div class="found">
    {#each projects as project (project.id)}
      <label>
        <input type="checkbox" bind:checked={chosen[project.id]} />
        <span class="grow name">
          <span class="truncate">{project.name}{#if project.inbox}<span class="muted">{' '}(to your inbox)</span>{/if}</span>
          {#if known[project.id]}<span class="small muted">{known[project.id]}. Importing it adds everything again.</span>{/if}
        </span>
        <span class="small muted">{count(project.tasks.length, 'task')}</span>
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
  <div class="row buttons">
    <button type="button" class="btn primary" disabled={busy || !(selected.length || extras.some(({ id }) => chosen[id]))} onclick={run}>{busy ? 'Importing…' : tasks || !extras.length ? `Import ${count(tasks, 'task')}` : 'Import'}</button>
    <button type="button" class="btn" disabled={busy} onclick={clear}>Cancel</button>
  </div>
{/if}

<style>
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
  .buttons { gap: 8px; }
</style>
