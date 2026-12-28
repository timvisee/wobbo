<script lang="ts">
  import { newId } from '../lib/actions'
  import { api } from '../lib/api'
  import { ImportError, readImport, type ImportProject } from '../lib/import'
  import { store } from '../lib/store.svelte'
  import { synchronize } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'

  let projects = $state.raw<ImportProject[]>([])
  let chosen = $state<Record<string, boolean>>({})
  let busy = $state(false)
  let input: HTMLInputElement

  const selected = $derived(projects.filter(({ id }) => chosen[id]))
  const tasks = $derived(selected.reduce((sum, project) => sum + project.tasks.length, 0))
  const unclear = $derived(selected.flatMap((project) => project.unclear))
  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

  async function read() {
    busy = true
    try {
      const found = []
      for (const file of input.files ?? []) found.push(...(await readImport(file.name, new Uint8Array(await file.arrayBuffer()), store.today, newId)))
      projects = found.filter((project) => project.tasks.length || (project.sections.length && !project.inbox))
      chosen = Object.fromEntries(projects.map(({ id }) => [id, true]))
      if (!projects.length) toast('There are no tasks in this file', { error: true })
    } catch (error) {
      showError(error instanceof ImportError ? error : new Error("This file can't be read"))
    }
    // Allow choosing the same file again.
    input.value = ''
    busy = false
  }

  async function run() {
    busy = true
    try {
      // The server recognizes when this is sent again after losing the connection.
      await api('POST', '/import', { projects: selected.map(({ unclear, ...project }) => project) }, undefined, 180_000)
      toast(`${count(tasks, 'task')} imported`)
      projects = []
      await synchronize()
    } catch (error) {
      showError(error)
    }
    busy = false
  }
</script>

<input type="file" multiple accept=".zip,.csv,.json" hidden aria-label="Files to import" bind:this={input} onchange={read} />
{#if !projects.length}
  <button type="button" class="btn" disabled={busy} onclick={() => input.click()}><Icon name="upload" size={16} />Choose files</button>
{:else}
  <div class="found">
    {#each projects as project (project.id)}
      <label>
        <input type="checkbox" bind:checked={chosen[project.id]} />
        <span class="grow truncate">{project.name}{#if project.inbox}<span class="muted">{' '}(to your inbox)</span>{/if}</span>
        <span class="small muted">{count(project.tasks.length, 'task')}</span>
      </label>
    {/each}
  </div>
  {#if unclear.length}
    <p class="small muted">{#if unclear.length === 1}The date “{unclear[0]}” wasn't understood, so it's{:else}{unclear.length} dates, such as “{unclear[0]}”, weren't understood, so they're{/if} added to the description instead.</p>
  {/if}
  <div class="row buttons">
    <button type="button" class="btn primary" disabled={busy || !selected.length} onclick={run}>{busy ? 'Importing…' : `Import ${count(tasks, 'task')}`}</button>
    <button type="button" class="btn" disabled={busy} onclick={() => (projects = [])}>Cancel</button>
  </div>
{/if}

<style>
  .found { margin-top: 12px; border: 1px solid var(--line); border-radius: 10px; max-height: 320px; overflow: auto; }
  label { display: flex; align-items: center; gap: 10px; padding: 9px 13px; cursor: pointer; }
  label + label { border-top: 1px solid var(--line-soft); }
  .btn { margin-top: 12px; }
  .buttons { gap: 8px; }
  p { margin-top: 10px; }
</style>
