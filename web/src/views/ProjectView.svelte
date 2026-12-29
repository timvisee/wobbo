<script lang="ts">
  import { settings } from '../lib/settings.svelte'
  import { CompletedTasks } from '../lib/completed.svelte'
  import { flushSync, untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
  import { imageOf, loadImage, lookOf } from '../lib/looks.svelte'
  import { isDrawing } from '../lib/looks'
  import { color } from '../lib/theme.svelte'
  import { go } from '../lib/router.svelte'
  import { addSection, deleteProject, deleteSection, removeMember, renameSection, reorderSections, reorderTasks, updateProject, updateTask } from '../lib/actions'
  import { isWaiting, membersOf, remembered, sectionsOf, store, task as findTask } from '../lib/store.svelte'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { setDragging } from '../lib/sync.svelte'
  import type { Project, Section } from '../lib/types'
  import { COMPARE, changeView, groupsOf, viewOf } from '../lib/view.svelte'
  import type { TaskGroup } from '../lib/views'
  import AddTask from '../ui/AddTask.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import CompletedRows from '../ui/CompletedRows.svelte'
  import CompletedList from '../ui/CompletedList.svelte'
  import Empty from '../ui/Empty.svelte'
  import Icon from '../ui/Icon.svelte'
  import Lazy from '../ui/Lazy.svelte'
  import LookHeader from '../ui/LookHeader.svelte'
  import Popover from '../ui/Popover.svelte'
  import ProjectDialog from '../ui/ProjectDialog.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import TemplateBanner from '../ui/TemplateBanner.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let { project }: { project: Project } = $props()

  const LookDialog = () => import('../ui/LookDialog.svelte')
  const ShareDialog = () => import('../ui/ShareDialog.svelte')

  // This component is recreated for every project.
  // The order used to be remembered per device. Take it along once.
  untrack(() => {
    const sort = localStorage.getItem(`sort:${project.id}`)
    localStorage.removeItem(`sort:${project.id}`)
    if ((sort === 'date' || sort === 'priority') && !project.view?.sort) changeView('project', { sort }, project)
  })
  let dialog = $state<'edit' | 'share' | 'look' | null>(null)
  /** Sections that are folded, as shown in lists. */
  // svelte-ignore state_referenced_locally
  const folded = remembered<string>(`folded:${project.id}`, '')
  const isFolded = (id: string) => !board && folded.value.includes(id)
  const fold = (id: string) => (folded.value = isFolded(id) ? folded.value.replace(id, '') : folded.value + id)
  let addingSection = $state(false)
  let editing = $state<string | null>(null)

  const owner = $derived(project.owner_id === store.user?.id)
  const members = $derived(membersOf(project.id))
  const look = $derived(lookOf(project))
  const banner = $derived(!!look && (isDrawing(look.header) || (look.header === 'image' && !!look.image)))
  $effect(() => {
    if (look?.header === 'image' && look.image) void loadImage(project.id, look.image)
  })
  const board = $derived(project.layout === 'board')
  const view = $derived(viewOf('project', project))
  const all = $derived(store.tasks.filter((task) => task.project_id === project.id && !task.parent_id && !task.completed_at))
  const tasks = $derived((view.waiting ? all : all.filter((task) => !isWaiting(task))).toSorted(COMPARE[view.sort]))
  const sections = $derived(sectionsOf(project.id))
  const bare = $derived(!all.length && !sections.length && !view.completed && !addingSection)
  const tasksIn = (id: string | null) => tasks.filter((task) => task.section_id === id)
  /** Show completed tasks where they were, instead of below everything. Other groups say little about those. */
  const inside = $derived(view.completed && view.group === 'section' && settings().completed_in === 'section')
  const completed = new CompletedTasks(() => (inside ? { projectId: project.id } : null))
  const completedBySection = $derived.by(() => {
    const tasks = completed.tasks ?? []
    const all = new Set(tasks.map(({ id }) => id))
    // Subtasks are part of the task that was completed with them.
    return Map.groupBy(tasks.filter(({ parent_id }) => !parent_id || !all.has(parent_id)), ({ section_id }) => section_id)
  })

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
    const count = all.filter((task) => task.section_id === section.id).length
    if (count && !confirm(`Delete “${section.name}”? The ${count} open task(s) in it go to the trash.`)) return
    deleteSection(section)
  }
  function drop(ids: string[], id: string, section_id: string | null) {
    const task = findTask(id)
    if (view.sort === 'manual') reorderTasks(ids, { task_id: id, project_id: project.id, section_id })
    else if (task && task.section_id !== section_id) updateTask(task, { section_id })
  }
  /** Groups can be moved between, other than those like “later”. */
  function dropInGroup({ tasks, input }: TaskGroup, id: string) {
    const task = findTask(id)
    if (task && input && !tasks.includes(task)) updateTask(task, input)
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
        <h2 class={{ truncate: !board }}>{section.name}</h2><span class="muted small">{count || ''}</span>
      </div>
      <Popover label="Section actions">
        {#snippet button()}<Icon name="more" />{/snippet}
        {#snippet children(close)}
          <div class="menu">
            <button type="button" onclick={() => { close(); editing = section.id }}><Icon name="edit" size={16} />Rename</button>
            {#if index > 0}<button type="button" onclick={() => { close(); moveSection(index, -1) }}>{#if board}<Icon name="left" size={16} />{:else}<span class="up"><Icon name="down" size={16} /></span>{/if}Move {board ? 'left' : 'up'}</button>{/if}
            {#if index < sections.length - 1}<button type="button" onclick={() => { close(); moveSection(index, 1) }}><Icon name={board ? 'right' : 'down'} size={16} />Move {board ? 'right' : 'down'}</button>{/if}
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
    <TaskList tasks={tasksIn(section_id)} card={board} ordered={view.sort === 'manual'} showWaiting={view.waiting} ondrop={(ids, id) => drop(ids, id, section_id)} />
    <AddTask defaults={{ project_id: project.id, section_id }} />
    {#if completedBySection.get(section_id)}<div class="inside" role="group" aria-label="Completed"><CompletedRows tasks={completedBySection.get(section_id)!} most={10} card={board} /></div>{/if}
  </div>
{/snippet}

{#if banner}<LookHeader look={look!} color={color(look!.tint ?? project.color)} picture={imageOf(look)} />{/if}
<div class={['page', { board, banner, bare }]}>
  {#if banner && look?.emoji}<div class="badge" aria-hidden="true">{look.emoji}</div>{/if}
  <header>
    <h1>{#if !banner && look?.emoji}<span aria-hidden="true">{look.emoji}</span>{' '}{/if}{project.name}{#if project.archived}{' '}<span class="muted small">Archived</span>{/if}</h1>
    <div class="tools">
    {#if members.length > 1}
      <button type="button" class="members" aria-label="People in this project" onclick={() => (dialog = 'share')}>
        {#each members.slice(0, 4) as member (member.id)}<Avatar id={member.id} name={member.name} size={26} />{/each}
        {#if members.length > 4}<span class="small muted">+{members.length - 4}</span>{/if}
      </button>
    {/if}
    {#if !project.is_inbox}
      <button type="button" class="pill" onclick={() => (dialog = 'share')}><Icon name="users" size={16} />Share</button>
    {/if}
    <ViewMenu page="project" {project} />
    <Popover label="Project actions">
      {#snippet button()}<Icon name="more" />{/snippet}
      {#snippet children(close)}
        <div class="menu">
          <button type="button" onclick={() => { close(); if (view.group !== 'section') changeView('project', { group: 'section' }, project); addingSection = true }}><Icon name="plus" size={16} />Add section</button>
          <button type="button" onclick={() => { close(); go(`/activity/${project.id}`) }}><Icon name="clock" size={16} />Activity</button>
          {#if !project.is_inbox}
            <button type="button" onclick={() => { close(); dialog = 'share' }}><Icon name="users" size={16} />{owner ? 'Share and guest links…' : 'People…'}</button>
            <button type="button" onclick={() => { close(); update({ favorite: !project.favorite }) }}>
              <Icon name="star" size={16} fill={project.favorite} />{project.favorite ? 'Remove from favorites' : 'Add to favorites'}
            </button>
            <button type="button" onclick={() => { close(); templateDialog.open = { use: true, to: project.id } }}><Icon name="plus" size={16} />Add from a template…</button>
            <button type="button" onclick={() => { close(); templateDialog.open = { save: project } }}><Icon name="template" size={16} />Save as template…</button>
          {/if}
          {#if owner}<button type="button" onclick={() => { close(); dialog = 'look' }}><Icon name="palette" size={16} />Look…</button>{/if}
          {#if !project.is_inbox}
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
    </div>
  </header>
  <TemplateBanner {project} />

  {#if view.group === 'section'}
  <div class="groups">
    {#if !board || tasksIn(null).length || completedBySection.has(null) || !sections.length}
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
  {:else}
  <div class="groups">
    {#each groupsOf(tasks, view, { project, all: board }) as group (group.key)}
      <section>
        {#if group.title}<div class="row section-title"><h2 class="truncate">{group.title}</h2><span class="muted small">{group.tasks.length || ''}</span></div>{/if}
        <div class="tasks">
          <TaskList tasks={group.tasks} card={board} hideDate={group.key === 'today'} showWaiting={view.waiting}
            ordered={view.group === 'none' && view.sort === 'manual'}
            ondrop={view.group === 'label' ? undefined : view.group === 'none' ? (view.sort === 'manual' ? (ids) => reorderTasks(ids) : undefined) : (_, id) => dropInGroup(group, id)} />
          {#if board && (group.input || view.group === 'none')}<AddTask defaults={{ project_id: project.id, ...group.input }} />{/if}
        </div>
      </section>
    {/each}
    {#if !board || !groupsOf(tasks, view, { project, all: board }).length}<AddTask defaults={{ project_id: project.id }} />{/if}
  </div>
  {/if}
  <div><WaitingHint page="project" {project} count={all.length - tasks.length} /></div>
  {#if bare}
    {#if project.is_inbox}
      <Empty icon="inbox" title="Your inbox is empty" text="New tasks land here unless you pick a project. Sort them out whenever it suits you." />
    {:else}
      <Empty icon="list" title="A fresh start" text="Add the first task, or paste a list to add several at once. Sections help to split up bigger projects." />
    {/if}
  {/if}
  {#if inside}
    {#if completed.missing}<p class="muted small">Completed tasks are not available right now.</p>
    {:else if completed.hasMore}<div><button type="button" class="btn" onclick={completed.more}>Show older completed tasks</button></div>{/if}
  {:else if view.completed}<div class="completed"><CompletedList projectId={project.id} /></div>{/if}
</div>

{#if dialog === 'edit'}<ProjectDialog {project} onclose={() => (dialog = null)} />{/if}
{#if dialog === 'look'}<Lazy load={LookDialog} dialog {project} onclose={() => (dialog = null)} />{/if}
{#if dialog === 'share'}<Lazy load={ShareDialog} dialog {project} onclose={() => (dialog = null)} />{/if}

<style>
  .tools { display: flex; align-items: center; gap: 8px; margin-left: auto; }
  section { margin-bottom: 26px; }
  .section-title { padding: 4px 2px; border-bottom: 1px solid var(--line); min-height: 39px; }
  .section-title h2 { min-width: 0; overflow-wrap: anywhere; }
  .name { min-width: 0; align-self: stretch; }
  @media (hover: hover) { .movable { cursor: grab; } }
  .sections section { background: var(--bg); }
  .sections section:focus { outline: none; }
  .fold { display: grid; place-items: center; width: 24px; height: 24px; margin: 0 -4px 0 -3px; border-radius: 6px; color: var(--muted); }
  .up { rotate: 180deg; }
  .fold:hover { background: var(--bg-hover); }
  .fold :global(svg) { transition: transform 0.12s; }
  .folded :global(svg) { transform: rotate(-90deg); }
  .section-form { margin: 4px 0; }
  .members { display: flex; align-items: center; padding: 2px; }
  .members :global(.avatar) { margin-left: -6px; box-shadow: 0 0 0 2px var(--bg); }
  .inside { margin-top: 6px; font-size: 13.5px; }
  .completed { max-width: 760px; }

  .banner { padding-top: 22px; }
  .badge { position: relative; width: max-content; margin: -56px 0 6px -3px; font-size: 44px; line-height: 1.15; }
  .board { --edge: 28px; max-width: none; padding-right: 0; display: flex; flex-direction: column; padding-bottom: 20px; min-height: 100%; }
  .board.banner { min-height: calc(100% - 132px); }
  .board header { padding-right: 28px; }
  /* Columns move all the way to the side of the page. */
  .board .groups { display: flex; align-items: flex-start; gap: 14px; overflow-x: auto; flex: 1; margin-left: calc(-1 * var(--edge)); padding: 0 var(--edge) 14px; }
  /* What to do first is right below, instead of at the bottom. */
  .bare .groups { flex: none; }
  /* Only for swiping. While dragging it would follow a section that moves. */
  @media (hover: none) { .board .groups { scroll-snap-type: x proximity; scroll-padding-inline: var(--edge); } }
  .board .sections { display: flex; align-items: flex-start; gap: 14px; flex: none; }
  .board section { width: 290px; flex: none; background: var(--bg-column); border-radius: 12px; padding: 6px 10px; margin: 0; scroll-snap-align: start; }
  .board .section-title { border: 0; }
  .board .new { background: none; }
  .new button { display: flex; align-items: center; gap: 8px; color: var(--muted); padding: 10px 4px; }
  .new button:hover { color: var(--accent); }
  @media (max-width: 760px) { .members { display: none; } .banner { padding-top: 14px; } .badge { margin-top: -44px; font-size: 38px; } .board.banner { min-height: calc(100% - 92px); } .board { --edge: 16px; } .board header { padding-right: 16px; } .board section { width: min(290px, 84vw); } }
  /* These stay together, and move below a name that doesn't fit next to them. */
  @media (max-width: 760px) { header { flex-wrap: wrap; row-gap: 4px; } .page > header h1 { flex: 1 1 auto; max-width: 100%; } }
</style>
