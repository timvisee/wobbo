<script lang="ts">
  // How to show the tasks on a page. Everything about that is in here.
  import { updateProject } from '../lib/actions'
  import { settings, updateSettings, type Settings } from '../lib/settings.svelte'
  import type { Project } from '../lib/types'
  import { changeView, viewOf } from '../lib/view.svelte'
  import { GROUPS, PAGES, SORTS, changesOf, type Group, type Page, type Sort } from '../lib/views'
  import Icon from './Icon.svelte'
  import Popover from './Popover.svelte'

  let { page, project }: { page: Page; project?: Project } = $props()

  const view = $derived(viewOf(page, project))
  const { sorts, groups } = $derived(PAGES[page] as { sorts: Sort[]; groups: Group[] })
  const changed = $derived(Object.keys(changesOf(page, view)).length > 0)
  const summary = $derived(
    [
      view.sort !== PAGES[page].view.sort && `sorted by ${SORTS[view.sort].toLowerCase()}`,
      view.group !== PAGES[page].view.group && (view.group === 'none' ? 'not grouped' : `grouped by ${GROUPS[view.group].toLowerCase()}`),
      page !== 'waiting' && view.waiting && 'with waiting tasks', view.completed && 'with completed tasks',
    ].filter(Boolean).join(', '),
  )
  const layouts = [['list', 'List'], ['board', 'Board']] as const
</script>

<div class={['view', { changed }]} title={summary ? `View: ${summary}` : undefined}>
  <Popover class="pill">
    {#snippet button()}<Icon name="settings" size={16} />View{#if changed}<span class="mark"></span><span class="visually-hidden"> ({summary})</span>{/if}{/snippet}
    {#snippet children()}
      <div class="panel">
        {#if project}
          <div class="layouts" role="group" aria-label="Layout">
            {#each layouts as [layout, name]}
              <button type="button" aria-pressed={project.layout === layout} onclick={() => updateProject(project, { layout })}><Icon name={layout} size={18} />{name}</button>
            {/each}
          </div>
        {/if}
        <label>Sort by
          <select class="field" value={view.sort} onchange={(event) => changeView(page, { sort: event.currentTarget.value as Sort }, project)}>
            {#each sorts as sort}<option value={sort}>{SORTS[sort]}</option>{/each}
          </select>
        </label>
        {#if groups.length}
          <label>Group by
            <select class="field" value={view.group} onchange={(event) => changeView(page, { group: event.currentTarget.value as Group }, project)}>
              {#each groups as group}<option value={group}>{GROUPS[group]}</option>{/each}
            </select>
          </label>
        {/if}
        {#if page !== 'waiting'}<label class="check"><input type="checkbox" checked={view.waiting} onchange={(event) => changeView(page, { waiting: event.currentTarget.checked }, project)} />Show waiting tasks</label>{/if}
        {#if project}
          <label class="check"><input type="checkbox" checked={view.completed} onchange={(event) => changeView(page, { completed: event.currentTarget.checked }, project)} />Show completed tasks</label>
          {#if view.completed}
            <label class="where">Completed
              <select class="field" value={settings().completed_in} onchange={(event) => updateSettings({ completed_in: event.currentTarget.value as Settings['completed_in'] })}>
                <option value="section">In their section</option>
                <option value="below">Below everything</option>
              </select>
            </label>
          {/if}
        {/if}
        {#if changed}<button type="button" class="link reset" onclick={() => changeView(page, PAGES[page].view, project)}>Back to the usual view</button>{/if}
      </div>
    {/snippet}
  </Popover>
</div>

<style>
  .view { display: contents; }
  .changed :global(.pill) { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 45%, var(--line)); }
  .mark { width: 7px; height: 7px; border-radius: 50%; background: var(--accent); }
  .panel { width: 248px; padding: 12px; display: grid; gap: 10px; }
  .layouts { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .layouts button { display: grid; justify-items: center; gap: 2px; padding: 8px; border: 1px solid var(--line); border-radius: 9px; font-size: 13px; font-weight: 600; }
  .layouts button:hover { background: var(--bg-hover); }
  .layouts [aria-pressed='true'] { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb, var(--accent) 9%, transparent); }
  label { display: grid; grid-template-columns: 78px 1fr; align-items: center; }
  .field { min-width: 0; padding: 6px 8px; }
  .check { display: flex; gap: 9px; cursor: pointer; }
  .reset { justify-self: start; font-size: 13px; }
</style>
