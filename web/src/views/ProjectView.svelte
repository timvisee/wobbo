<script lang="ts">
  import { flushSync, untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
  import { go } from '../lib/router.svelte'
  import { addSection, deleteProject, deleteSection, removeMember, renameSection, reorderSections, reorderTasks, updateProject } from '../lib/actions'
  import { byDate, byPosition, byPriority, membersOf, remembered, sectionsOf, store } from '../lib/store.svelte'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { setDragging } from '../lib/sync.svelte'
  import type { Project, Section } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import CompletedList from '../ui/CompletedList.svelte'
  import Empty from '../ui/Empty.svelte'
  import Icon from '../ui/Icon.svelte'
  import Popover from '../ui/Popover.svelte'
  import ProjectDialog from '../ui/ProjectDialog.svelte'
  import ShareDialog from '../ui/ShareDialog.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import TemplateBanner from '../ui/TemplateBanner.svelte'

  let { project }: { project: Project } = $props()

  // This component is recreated for every project.
  // svelte-ignore state_referenced_locally
  const sorting = remembered<'manual' | 'date' | 'priority'>(`sort:${project.id}`, 'manual')
  let dialog = $state<'edit' | 'share' | null>(null)
  let showCompleted = $state(false)
  /** Sections that are folded, as shown in lists. */
  // svelte-ignore state_referenced_locally
  const folded = remembered<string>(`folded:${project.id}`, '')
  const isFolded = (id: string) => !board && folded.value.includes(id)
  const fold = (id: string) => (folded.value = isFolded(id) ? folded.value.replace(id, '') : folded.value + id)
  let addingSection = $state(false)
  let editing = $state<string | null>(null)

  const owner = $derived(project.owner_id === store.user?.id)
  const members = $derived(membersOf(project.id))
  const board = $derived(project.layout === 'board')
  const compare = $derived({ manual: byPosition, date: byDate, priority: byPriority }[sorting.value])
  const tasks = $derived(
    store.tasks.filter((task) => task.project_id === project.id && !task.parent_id && !task.completed_at).sort(compare),
  )
  const sections = $derived(sectionsOf(project.id))
  const tasksIn = (id: string | null) => tasks.filter((task) => task.section_id === id)

  // Sections are dragged by their name. The library decides on the order until
  // they are dropped.
  let items = $state.raw<Section[]>(untrack(() => sections))
  let grabbed = $state(false)
  let dragging = $state(false)
  $effect.pre(() => {
    const next = sections
    if (!untrack(() => dragging)) items = next
  })
  function grab(event: MouseEvent) {
    if (event.button !== 0 || sections.length < 2 || !matchMedia('(hover: hover)').matches) return
    grabbed = true
    // Before the event reaches the section, which has to respond to it.
    flushSync()
    addEventListener('mouseup', () => (grabbed = false), { once: true })
  }
  const handle = (element: HTMLElement) => {
    // Directly, as Svelte handles this event after the section did.
    element.addEventListener('mousedown', grab)
    return () => element.removeEventListener('mousedown', grab)
  }
  function onconsider(event: CustomEvent<DndEvent<Section>>) {
    if (event.target !== event.currentTarget) return
    if (event.detail.info.trigger === TRIGGERS.DRAG_STARTED) setDragging(true)
    dragging = true
    items = event.detail.items
  }
  function onfinalize(event: CustomEvent<DndEvent<Section>>) {
    if (event.target !== event.currentTarget) return
    dragging = grabbed = false
    items = event.detail.items
    setDragging(false)
    const ids = items.map(({ id }) => id)
    if (ids.some((id, i) => id !== sections[i]?.id)) reorderSections(project, ids)
  }

  const update = (input: Partial<Project>) =>
    updateProject(project, input)

  function remove() {
    if (!confirm(`Delete “${project.name}” and everything in it? This can't be undone.`)) return
    // Before leaving, as the project is no longer passed in after that.
    deleteProject(project)
    go('/today')
  }
  function leave() {
    if (!confirm(`Leave “${project.name}”? You need a new invite to get back in.`)) return
    removeMember(project, store.user!.id)
    go('/today')
  }

  function saveSection(event: SubmitEvent, section: Section | null) {
    event.preventDefault()
    const input = (event.currentTarget as HTMLFormElement).elements.namedItem('name') as HTMLInputElement
    const name = input.value.trim()
    if (section) {
      editing = null
      if (name && name !== section.name) renameSection(section, name)
    } else if (name) {
      addSection(project, name)
      input.value = ''
    } else {
      addingSection = false
    }
  }
  function moveSection(index: number, by: number) {
    const ids = sections.map(({ id }) => id)
    ids.splice(index + by, 0, ...ids.splice(index, 1))
    reorderSections(project, ids)
  }
  function confirmDeleteSection(section: Section) {
    const count = tasks.filter((task) => task.section_id === section.id).length
    if (count && !confirm(`Delete “${section.name}”? The ${count} open task(s) in it go to the trash.`)) return
    deleteSection(section)
  }
  const focus = (element: HTMLInputElement) => element.select()
</script>

{#snippet sectionForm(section: Section | null)}
  <form class="section-form row" onsubmit={(event) => saveSection(event, section)}>
    <input class="field" name="name" aria-label="Section name" placeholder="Section name" value={section?.name ?? ''} maxlength="120" {@attach focus}
      onkeydown={(event) => { if (event.key === 'Escape') { editing = null; addingSection = false } }} />
    <button class="btn primary">{section ? 'Save' : 'Add'}</button>
  </form>
{/snippet}

{#snippet heading(section: Section, index: number, count: number)}
  {#if editing === section.id}
    {@render sectionForm(section)}
  {:else}
    <div class="row section-title">
      {#if !board}
        <button type="button" class={['fold', { folded: isFolded(section.id) }]} aria-expanded={!isFolded(section.id)} aria-label="Show tasks in {section.name}" onclick={() => fold(section.id)}><Icon name="down" size={16} /></button>
      {/if}
      <div class={['row grow name', { movable: sections.length > 1 }]} title={sections.length > 1 ? 'Drag to move' : undefined} {@attach handle}>
        <h2 class="truncate">{section.name}</h2><span class="muted small">{count || ''}</span>
      </div>
      <Popover label="Section actions">
        {#snippet button()}<Icon name="more" />{/snippet}
        {#snippet children(close)}
          <div class="menu">
            <button type="button" onclick={() => { close(); editing = section.id }}><Icon name="edit" size={16} />Rename</button>
            {#if index > 0}<button type="button" onclick={() => { close(); moveSection(index, -1) }}><Icon name="left" size={16} />Move {board ? 'left' : 'up'}</button>{/if}
            {#if index < sections.length - 1}<button type="button" onclick={() => { close(); moveSection(index, 1) }}><Icon name="right" size={16} />Move {board ? 'right' : 'down'}</button>{/if}
            <hr />
            <button type="button" class="danger" onclick={() => { close(); confirmDeleteSection(section) }}><Icon name="trash" size={16} />Delete</button>
          </div>
        {/snippet}
      </Popover>
    </div>
  {/if}
{/snippet}

{#snippet content(section_id: string | null)}
  <div class="tasks">
    <TaskList tasks={tasksIn(section_id)} card={board} ordered={sorting.value === 'manual'}
      ondrop={sorting.value === 'manual' ? (ids, task_id) => reorderTasks(ids, { task_id, project_id: project.id, section_id }) : undefined} />
    <AddTask defaults={{ project_id: project.id, section_id }} />
  </div>
{/snippet}

<div class={['page', { board }]}>
  <header>
    <h1>{project.name}{#if project.archived}{' '}<span class="muted small">Archived</span>{/if}</h1>
    {#if members.length > 1}
      <button type="button" class="members" aria-label="People in this project" onclick={() => (dialog = 'share')}>
        {#each members.slice(0, 4) as member (member.id)}<Avatar id={member.id} name={member.name} size={26} />{/each}
        {#if members.length > 4}<span class="small muted">+{members.length - 4}</span>{/if}
      </button>
    {:else if !project.is_inbox}
      <button type="button" class="pill" onclick={() => (dialog = 'share')}><Icon name="users" size={16} />Share</button>
    {/if}
    <button type="button" class="icon-btn" title={board ? 'Show as list' : 'Show as board'} aria-label={board ? 'Show as list' : 'Show as board'}
      onclick={() => update({ layout: board ? 'list' : 'board' })}><Icon name={board ? 'list' : 'board'} /></button>
    <Popover label="Project actions">
      {#snippet button()}<Icon name="more" />{/snippet}
      {#snippet children(close)}
        <div class="menu">
          {#each [['manual', 'Sort manually'], ['date', 'Sort by date'], ['priority', 'Sort by priority']] as const as [value, name]}
            <button type="button" onclick={() => { sorting.value = value; close() }}>
              <Icon name="sort" size={16} />{name}{#if sorting.value === value}<span class="end"><Icon name="check" size={16} /></span>{/if}
            </button>
          {/each}
          <hr />
          <button type="button" onclick={() => { close(); addingSection = true }}><Icon name="plus" size={16} />Add section</button>
          <button type="button" onclick={() => { close(); showCompleted = !showCompleted }}><Icon name="done" size={16} />{showCompleted ? 'Hide' : 'Show'} completed</button>
          {#if !project.is_inbox}
            <button type="button" onclick={() => { close(); update({ favorite: !project.favorite }) }}>
              <Icon name="star" size={16} fill={project.favorite} />{project.favorite ? 'Remove from favorites' : 'Add to favorites'}
            </button>
            <button type="button" onclick={() => { close(); templateDialog.open = { save: project } }}><Icon name="template" size={16} />Save as template…</button>
            <hr />
            {#if owner}
              <button type="button" onclick={() => { close(); dialog = 'edit' }}><Icon name="edit" size={16} />Edit</button>
              <button type="button" onclick={() => { close(); update({ archived: !project.archived }) }}><Icon name="archive" size={16} />{project.archived ? 'Unarchive' : 'Archive'}</button>
              <button type="button" class="danger" onclick={() => { close(); remove() }}><Icon name="trash" size={16} />Delete</button>
            {:else}
              <button type="button" class="danger" onclick={() => { close(); leave() }}><Icon name="logout" size={16} />Leave</button>
            {/if}
          {/if}
        </div>
      {/snippet}
    </Popover>
  </header>
  <TemplateBanner {project} />

  <div class="groups">
    {#if !board || tasksIn(null).length || !sections.length}
      <section>
        {#if board}<div class="row section-title"><h2 class="muted">No section</h2></div>{/if}
        {@render content(null)}
      </section>
    {/if}
    {#if items.length}
      <div class="sections" {onconsider} {onfinalize}
        {@attach fromAction(dndzone, () => ({ items, type: 'section', flipDurationMs: 0, dragDisabled: !grabbed, useCursorForDetection: true, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {} }))}>
        {#each items as section, i (section.id)}
          <section>
            {@render heading(section, i, tasksIn(section.id).length)}
            {#if !isFolded(section.id)}{@render content(section.id)}{/if}
          </section>
        {/each}
      </div>
    {/if}
    {#if addingSection}
      <section>{@render sectionForm(null)}</section>
    {:else if board}
      <section class="new"><button type="button" onclick={() => (addingSection = true)}><Icon name="plus" size={16} />Add section</button></section>
    {/if}
  </div>
  {#if !tasks.length && !sections.length && !showCompleted && !addingSection}
    {#if project.is_inbox}
      <Empty icon="inbox" title="Your inbox is empty" text="New tasks land here unless you pick a project. Sort them out whenever it suits you." />
    {:else}
      <Empty icon="list" title="A fresh start" text="Add the first task, or paste a list to add several at once. Sections help to split up bigger projects." />
    {/if}
  {/if}
  {#if showCompleted}<div class="completed"><CompletedList projectId={project.id} /></div>{/if}
</div>

{#if dialog === 'edit'}<ProjectDialog {project} onclose={() => (dialog = null)} />{/if}
{#if dialog === 'share'}<ShareDialog {project} onclose={() => (dialog = null)} />{/if}

<style>
  section { margin-bottom: 26px; }
  .section-title { padding: 4px 2px; border-bottom: 1px solid var(--line); min-height: 39px; }
  .section-title h2 { overflow-wrap: anywhere; }
  .name { min-width: 0; align-self: stretch; }
  @media (hover: hover) { .movable { cursor: grab; } }
  .sections section { background: var(--bg); }
  .sections section:focus { outline: none; }
  .fold { display: grid; place-items: center; width: 24px; height: 24px; margin: 0 -4px 0 -3px; border-radius: 6px; color: var(--muted); }
  .fold:hover { background: var(--bg-hover); }
  .fold :global(svg) { transition: transform 0.12s; }
  .folded :global(svg) { transform: rotate(-90deg); }
  .section-form { margin: 4px 0; }
  .members { display: flex; align-items: center; padding: 2px; }
  .members :global(.avatar) { margin-left: -6px; box-shadow: 0 0 0 2px var(--bg); }
  .completed { max-width: 760px; }

  .board { max-width: none; padding-right: 0; display: flex; flex-direction: column; padding-bottom: 20px; min-height: 100%; }
  .board header { padding-right: 28px; }
  .board .groups { display: flex; align-items: flex-start; gap: 14px; overflow-x: auto; flex: 1; padding-bottom: 14px; }
  /* Only for swiping. While dragging it would follow a section that moves. */
  @media (hover: none) { .board .groups { scroll-snap-type: x proximity; } }
  .board .sections { display: flex; align-items: flex-start; gap: 14px; flex: none; }
  .board section { width: 290px; flex: none; background: var(--bg-column); border-radius: 12px; padding: 6px 10px; margin: 0; scroll-snap-align: start; }
  .board .section-title { border: 0; }
  .board .new { background: none; }
  .new button { display: flex; align-items: center; gap: 8px; color: var(--muted); padding: 10px 4px; }
  .new button:hover { color: var(--accent); }
  @media (max-width: 760px) { .board header { padding-right: 16px; } .board section { width: min(290px, 84vw); } }
</style>
