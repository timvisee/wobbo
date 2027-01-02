<script lang="ts">
  import { askFirst, quoted } from '../lib/question.svelte'
  import { settings, uses } from '../lib/settings.svelte'
  import { CompletedTasks } from '../lib/completed.svelte'
  import { flushSync, tick, untrack } from 'svelte'
  import { fromAction } from 'svelte/attachments'
  import { TRIGGERS, dndzone, type DndEvent } from 'svelte-dnd-action'
  import { imageOf, loadImage, lookOf } from '../lib/looks.svelte'
  import { isDrawing } from '../lib/looks'
  import { color } from '../lib/theme.svelte'
  import { go } from '../lib/router.svelte'
  import { isLost, toContent } from '../lib/focus'
  import { archiveProject, addSection, archiveSection, confirmDeleteProject, confirmLeaveProject, deleteSection, renameSection, reorderSections, reorderTasks, updateProject, updateTask, updateTasks } from '../lib/actions'
  import { dropPlace, keepTint } from '../lib/dragging'
  import { clearSelection, targetsOf } from '../lib/selection.svelte'
  import { foldedSections } from '../lib/folding.svelte'
  import { allSectionsOf, byPosition, isDraft, isPutAway, isWaiting, membersOf, sectionsOf, sorted, store, task as findTask } from '../lib/store.svelte'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { setDragging } from '../lib/sync.svelte'
  import { announce, toast } from '../lib/toasts.svelte'
  import type { Project, Section, Task } from '../lib/types'
  import { COMPARE, changeView, groupsOf, viewOf } from '../lib/view.svelte'
  import { SORTS, type TaskGroup } from '../lib/views'
  import AddTask from '../ui/AddTask.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import CompletedRows from '../ui/CompletedRows.svelte'
  import CompletedList from '../ui/CompletedList.svelte'
  import DoubleBanner from '../ui/DoubleBanner.svelte'
  import Empty from '../ui/Empty.svelte'
  import { finishStep } from '../ui/GettingStarted.svelte'
  import Icon from '../ui/Icon.svelte'
  import Lazy from '../ui/Lazy.svelte'
  import LookHeader from '../ui/LookHeader.svelte'
  import { onContextMenu } from '../lib/context-menu'
  import Popover from '../ui/Popover.svelte'
  import ProjectDialog from '../ui/ProjectDialog.svelte'
  import TaskList from '../ui/TaskList.svelte'
  import TemplateBanner from '../ui/TemplateBanner.svelte'
  import ViewMenu from '../ui/ViewMenu.svelte'
  import WaitingHint from '../ui/WaitingHint.svelte'

  let { project }: { project: Project } = $props()
  $effect(() => { if (project.owner_id !== store.user?.id) finishStep('open') })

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
  /** Only in lists, as a board has room for all. */
  const isFolded = (id: string) => !board && (foldedSections.get(id) ?? settings().fold_sections)
  const fold = (id: string) => foldedSections.set(id, !isFolded(id))
  let addingSection = $state(false)
  /** The section that a new one goes in front of, instead of at the end. */
  let addingBefore = $state<string | null>(null)
  /** Stands in for a section that doesn't have a name yet. */
  const NEW = 'new'
  let editing = $state<string | null>(null)

  const owner = $derived(project.owner_id === store.user?.id)
  const members = $derived(membersOf(project.id))
  const doubles = $derived(store.doubles?.filter(({ project_id, other_id }) => project_id === project.id || other_id === project.id) ?? [])
  const look = $derived(lookOf(project))
  const banner = $derived(!!look && ((look.header === 'image' && !!look.image) || isDrawing(look.header)))
  $effect(() => {
    if (look?.header === 'image' && look.image) void loadImage(project.id, look.image)
  })
  const board = $derived(project.layout === 'board')
  const view = $derived(viewOf('project', project))
  const all = $derived(store.tasks.filter((task) => task.project_id === project.id && !task.parent_id && !task.completed_at && !isPutAway(task)))
  const tasks = $derived(sorted(view.waiting ? all : all.filter((task) => !isWaiting(task)), COMPARE[view.sort]))
  const sections = $derived(sectionsOf(project.id))
  const archived = $derived(allSectionsOf(project.id).filter((section) => section.archived))
  let showArchived = $state(false)
  const putAway = (id: string) => store.tasks.filter((task) => task.section_id === id && !task.parent_id && !task.completed_at).toSorted(byPosition)
  const bare = $derived(!all.length && !sections.length && !archived.length && !view.completed && !addingSection)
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
    const at = sections.findIndex(({ id }) => id === addingBefore)
    const next = at < 0 ? sections : sections.toSpliced(at, 0, { id: NEW, project_id: project.id, name: '', position: 0 })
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
    const ids = items.flatMap(({ id }) => (id === NEW ? [] : [id]))
    if (ids.some((id, i) => id !== sections[i]?.id)) reorderSections(project, ids)
  }

  const update = (input: Partial<Project>) =>
    updateProject(project, input)

  function saveSection(event: SubmitEvent, section: Section | null) {
    event.preventDefault()
    const input = (event.currentTarget as HTMLFormElement).elements.namedItem('name') as HTMLInputElement
    const name = input.value.trim()
    if (section) {
      void closeForm(section)
      if (name && name !== section.name) renameSection(section, name)
    } else if (name) {
      const id = addSection(project, name)
      // To see what goes in it.
      if (settings().fold_sections) foldedSections.set(id, false)
      input.value = ''
      if (addingBefore) {
        const ids = sections.flatMap((other) => (other.id === id ? [] : other.id === addingBefore ? [id, other.id] : [other.id]))
        reorderSections(project, ids)
        addingBefore = null
        void tick().then(() => focusSection(id))
      }
    } else {
      void closeForm(null)
    }
  }
  const dismissForm = () => {
    editing = addingBefore = null
    addingSection = false
  }
  /** Going elsewhere without typing anything. Switching to another window doesn't count. */
  function leaveForm(event: FocusEvent, section: Section | null) {
    const form = event.currentTarget as HTMLFormElement
    if (!document.hasFocus() || form.contains(event.relatedTarget as Node | null)) return
    if ((form.elements.namedItem('name') as HTMLInputElement).value.trim() === (section?.name ?? '')) dismissForm()
  }
  function moveSection(index: number, by: number) {
    const ids = sections.map(({ id }) => id)
    ids.splice(index + by, 0, ...ids.splice(index, 1))
    reorderSections(project, ids)
    announce(`Moved to ${index + by + 1} of ${ids.length}`)
    tick().then(() => focusSection(ids[index + by]))
  }
  async function confirmDeleteSection(section: Section) {
    const count = store.tasks.filter((task) => task.section_id === section.id && !task.parent_id && !task.completed_at).length
    const text = count ? `${count === 1 ? 'The open task in it goes' : `The ${count} open tasks in it go`} to the trash, and so do completed ones.` : 'Completed tasks in it go to the trash.'
    if (!(await askFirst({ title: `Delete the section ${quoted(section.name)}?`, text, button: 'Delete section', danger: true }))) return
    if (!store.sections.some(({ id }) => id === section.id)) return
    deleteSection(section)
    await tick()
    // Closing the question is done by then.
    setTimeout(() => { if (isLost()) toContent() })
  }
  /** The rest of the selection comes along, right below it. */
  function together(ids: string[], id: string): [ids: string[], others: Task[]] {
    const task = findTask(id)
    const others = task ? targetsOf(task).filter((other) => other !== task && !other.parent_id).toSorted(COMPARE[view.sort]) : []
    const moved = others.map((other) => other.id)
    return [ids.filter((each) => !moved.includes(each)).flatMap((each) => (each === id ? [id, ...moved] : [each])), others]
  }
  /** What was done with the selection is done. */
  const finish = (task?: Task) => { if (task && targetsOf(task).length > 1) clearSelection() }
  function drop(dropped: string[], id: string, section_id: string | null) {
    const task = findTask(id)
    const [ids, others] = together(dropped, id)
    if (others.length) {
      const elsewhere = others.filter((other) => other.section_id !== section_id)
      if (elsewhere.length) updateTasks(elsewhere, () => ({ project_id: project.id, section_id }))
    }
    if (view.sort === 'manual') reorderTasks(ids, { task_id: id, project_id: project.id, section_id })
    else if (task && task.section_id !== section_id) updateTask(task, { section_id })
    else if (task && !others.length && dropped.join() !== tasksIn(section_id).map(({ id }) => id).join())
      // It goes back, which looks like a mistake without saying why.
      toast(`Tasks here have a fixed order: ${SORTS[view.sort].toLowerCase()}`, { action: { label: 'Sort by hand', run: () => changeView('project', { sort: 'manual' }, project) } })
    finish(task)
  }
  /** Groups can be moved between, other than those like “later”. */
  function dropInGroup({ tasks, input }: TaskGroup, dropped: string[], id: string) {
    const task = findTask(id)
    if (!task || !input) return
    const moved = targetsOf(task).filter((each) => !tasks.includes(each))
    if (moved.length) updateTasks(moved, () => input, input.due_date !== undefined ? 'rescheduled' : 'changed')
    else if (targetsOf(task).length === 1 && dropped.join() !== tasks.map(({ id }) => id).join())
      toast('Tasks in these groups have a fixed order', { action: { label: 'Show sections', run: () => changeView('project', { sort: 'manual', group: 'section' }, project) } })
    finish(task)
  }
  /** Near the side, the library scrolls faster and faster, as it starts over without stopping what
   * it did before. That races past the next column on a phone, so only move a little per frame. */
  function calm(element: HTMLElement) {
    let last: unknown
    element.scrollBy = ((x: number, y: number) => {
      const { currentTime } = document.timeline
      if (currentTime === last) return
      last = currentTime
      Element.prototype.scrollBy.call(element, Math.max(-9, Math.min(x, 9)), y)
    }) as typeof element.scrollBy
  }
  function focus(element: HTMLInputElement) {
    element.focus()
    element.select()
    // With the button next to it.
    element.form?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }
  /** Where the form for a section was opened, which takes the place of that. */
  async function closeForm(section: Section | null) {
    const next = sections.find(({ id }) => id === addingBefore)
    dismissForm()
    await tick()
    if (section ?? next) focusSection((section ?? next)!.id)
    else document.querySelector<HTMLElement>('main .new button, main [aria-label="Project actions"]')?.focus()
  }
  const focusSection = (id: string) =>
    document.querySelector<HTMLElement>(`main [data-section="${CSS.escape(id)}"] [aria-label="Section actions"]`)?.focus({ preventScroll: true })
  /** Of which section the menu is open. */
  let sectionMenu = $state.raw<{ id: string; at?: { x: number; y: number } }>()
</script>

{#snippet sectionForm(section: Section | null)}
  <form class="section-form row" onsubmit={(event) => saveSection(event, section)} onfocusout={(event) => leaveForm(event, section)}>
    <input class="field" name="name" aria-label="Section name" placeholder="Section name" value={section?.name ?? ''} maxlength="120" {@attach focus}
      onkeydown={(event) => { if (event.key === 'Escape') { event.stopPropagation(); void closeForm(section) } }} />
    <button class="btn primary">{section ? 'Save' : 'Add'}</button>
  </form>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
{#snippet heading(section: Section, index: number, count: number)}
  {#if editing === section.id}
    {@render sectionForm(section)}
  {:else}
    <div class={['row section-title', { lined: !board }]} data-section={section.id} data-drop={isFolded(section.id) ? dropPlace(project.id, section.id) : undefined} oncontextmenu={onContextMenu((at) => (sectionMenu = { id: section.id, at }))}>
      {#if !board}
        <button type="button" class={['fold', { folded: isFolded(section.id) }]} aria-expanded={!isFolded(section.id)} aria-label="Show tasks in {section.name}" onclick={() => fold(section.id)}><Icon name="down" size={16} /></button>
      {/if}
      <div class={['row grow name', { movable: sections.length > 1 }]} title={sections.length > 1 ? 'Drag to move' : undefined} {@attach handle}>
        <h2 class={{ truncate: !board }}>{section.name}</h2><span class="muted small">{count || ''}</span>
      </div>
      <Popover label="Section actions" bind:open={() => sectionMenu?.id === section.id, (open) => (sectionMenu = open ? { id: section.id, at: sectionMenu?.at } : undefined)} bind:at={() => sectionMenu?.at, (at) => { if (sectionMenu) sectionMenu = { ...sectionMenu, at } }}>
        {#snippet button()}<Icon name="more" />{/snippet}
        {#snippet children(close)}
          <div class="menu">
            <button type="button" onclick={() => { close(); editing = section.id }}><Icon name="edit" size={16} />Rename</button>
            <button type="button" onclick={() => { close(); addingSection = false; addingBefore = section.id }}><Icon name="plus" size={16} />Add section {board ? 'to the left' : 'above'}</button>
            {#if index > 0}<button type="button" onclick={() => { close(); moveSection(index, -1) }}>{#if board}<Icon name="left" size={16} />{:else}<span class="up"><Icon name="down" size={16} /></span>{/if}Move {board ? 'left' : 'up'}</button>{/if}
            {#if index < sections.length - 1}<button type="button" onclick={() => { close(); moveSection(index, 1) }}><Icon name={board ? 'right' : 'down'} size={16} />Move {board ? 'right' : 'down'}</button>{/if}
            <hr />
            {#if !isDraft(project)}<button type="button" onclick={() => { close(); archiveSection(section); void tick().then(() => { if (isLost()) toContent() }) }}><Icon name="archive" size={16} />Archive</button>{/if}
            <button type="button" class="danger" onclick={() => { close(); confirmDeleteSection(section) }}><Icon name="trash" size={16} />Delete</button>
          </div>
        {/snippet}
      </Popover>
    </div>
  {/if}
{/snippet}

{#snippet content(section_id: string | null)}
  <div class={['tasks', { column: board, fill: board && !completedBySection.get(section_id) }]} data-scrolls={board || undefined}>
    <TaskList tasks={tasksIn(section_id)} card={board} ordered={view.sort === 'manual'} showWaiting={view.waiting} ondrop={(ids, id) => drop(ids, id, section_id)} />
    <div class="adding"><AddTask large={board} defaults={{ project_id: project.id, section_id }} /></div>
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
          <button type="button" onclick={() => { close(); if (view.group !== 'section') changeView('project', { group: 'section' }, project); addingBefore = null; addingSection = true }}><Icon name="plus" size={16} />Add section</button>
          <button type="button" onclick={() => { close(); go(`/activity/${project.id}`) }}><Icon name="clock" size={16} />Activity</button>
          {#if !project.is_inbox}
            <button type="button" onclick={() => { close(); dialog = 'share' }}><Icon name="users" size={16} />{owner ? 'Share and guest links…' : 'People…'}</button>
            <button type="button" onclick={() => { close(); update({ favorite: !project.favorite }) }}>
              <Icon name="star" size={16} fill={project.favorite} />{project.favorite ? 'Remove from favorites' : 'Add to favorites'}
            </button>
            {#if uses('templates')}
              <button type="button" onclick={() => { close(); templateDialog.open = { use: true, to: project.id } }}><Icon name="plus" size={16} />Add from a template…</button>
              <button type="button" onclick={() => { close(); templateDialog.open = { save: project } }}><Icon name="template" size={16} />Save as template…</button>
            {/if}
          {/if}
          <button type="button" onclick={() => { close(); dialog = 'look' }}><Icon name="palette" size={16} />Look…</button>
          {#if !project.is_inbox}
            <hr />
            <button type="button" onclick={() => { close(); dialog = 'edit' }}><Icon name="edit" size={16} />Edit</button>
            {#if owner}
              <button type="button" onclick={() => { close(); archiveProject(project, !project.archived) }}><Icon name="archive" size={16} />{project.archived ? 'Unarchive' : 'Archive'}</button>
              <button type="button" class="danger" onclick={() => { close(); void confirmDeleteProject(project) }}><Icon name="trash" size={16} />Delete</button>
            {:else}
              <button type="button" class="danger" onclick={() => { close(); void confirmLeaveProject(project) }}><Icon name="logout" size={16} />Leave</button>
            {/if}
          {/if}
        </div>
      {/snippet}
    </Popover>
    </div>
  </header>
  <TemplateBanner {project} />
  {#each doubles as double (double.project_id + double.other_id)}<DoubleBanner {double} here={project.id} />{/each}

  {#if view.group === 'section'}
  <div class="groups" {@attach calm}>
    {#if !board || tasksIn(null).length || completedBySection.has(null) || !sections.length}
      <section>
        {#if board}<div class="row section-title"><h2 class="muted">No section</h2><span class="muted small">{tasksIn(null).length || ''}</span></div>{/if}
        {@render content(null)}
      </section>
    {/if}
    {#if items.length}
      <div class="sections" {onconsider} {onfinalize}
        {@attach fromAction(dndzone, () => ({ items, type: 'section', flipDurationMs: 0, dragDisabled: !grabbed, useCursorForDetection: true, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {}, morphDisabled: true, transformDraggedElement: keepTint }))}>
        {#each items as section (section.id)}
          <section>
            {#if section.id === NEW}
              {@render sectionForm(null)}
            {:else}
              {@render heading(section, sections.indexOf(section), tasksIn(section.id).length)}
              {#if !isFolded(section.id)}{@render content(section.id)}{/if}
            {/if}
          </section>
        {/each}
      </div>
    {/if}
    {#if addingSection}
      <section>{@render sectionForm(null)}</section>
    {:else if board}
      <section class="new"><button type="button" onclick={() => { addingBefore = null; addingSection = true }}><Icon name="plus" size={16} />Add section</button></section>
    {/if}
  </div>
  {:else}
  <div class="groups" {@attach calm}>
    {#each groupsOf(tasks, view, { project, all: board }) as group (group.key)}
      <section>
        {#if group.title}<div class={['row section-title', { lined: !board }]}><h2 class="truncate">{group.title}</h2><span class="muted small">{group.tasks.length || ''}</span></div>{/if}
        <div class={['tasks', { column: board, fill: board }]} data-scrolls={board || undefined}>
          <TaskList tasks={group.tasks} card={board} hideDate={group.key === 'today'} showWaiting={view.waiting}
            ordered={view.group === 'none' && view.sort === 'manual'}
            ondrop={view.group === 'label' ? undefined : view.group === 'none' ? (view.sort === 'manual' ? (ids, id) => { reorderTasks(together(ids, id)[0]); finish(findTask(id)) } : undefined) : (ids, id) => dropInGroup(group, ids, id)} />
          {#if board && (group.input || view.group === 'none')}<div class="adding"><AddTask large defaults={{ project_id: project.id, ...group.input }} /></div>{/if}
        </div>
      </section>
    {/each}
    {#if !board || !groupsOf(tasks, view, { project, all: board }).length}<AddTask defaults={{ project_id: project.id }} />{/if}
  </div>
  {/if}
  {#if archived.length}
    <div class="archived">
      <button type="button" class="hint" aria-expanded={showArchived} onclick={() => (showArchived = !showArchived)}><Icon name="archive" size={15} />{showArchived ? 'Hide' : 'Show'} archived sections ({archived.length})</button>
      {#if showArchived}
        {#each archived as section (section.id)}
          {let tasks = $derived(putAway(section.id))}
          <section>
            <div class="row section-title lined">
              <div class="row grow name"><h2 class="truncate muted">{section.name}</h2><span class="muted small">{tasks.length || ''}</span></div>
              <button type="button" class="pill" aria-label="Unarchive {section.name}" onclick={() => archiveSection(section, false)}>Unarchive</button>
              <button type="button" class="pill" aria-label="Delete {section.name}" title="Delete" onclick={() => confirmDeleteSection(section)}><Icon name="trash" size={16} /></button>
            </div>
            {#if tasks.length}<TaskList {tasks} showWaiting />{:else}<p class="muted small">No open tasks</p>{/if}
          </section>
        {/each}
      {/if}
    </div>
  {/if}
  <div><WaitingHint page="project" {project} count={all.length - tasks.length} /></div>
  {#if bare}
    {#if project.is_inbox}
      <Empty mood="calm" title="Your inbox is empty" text="New tasks land here unless you pick a project. Sort them out whenever it suits you." />
    {:else}
      <Empty mood="hello" title="A fresh start" text="Add the first task, or paste a list to add several at once. Sections help to split up bigger projects." />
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
  .section-title { padding: 4px 2px; min-height: 39px; }
  /* Not by what is around it, as a section isn't in the board anymore while it is dragged. */
  .lined { border-bottom: 1px solid var(--line); }
  .section-title h2 { min-width: 0; overflow-wrap: anywhere; }
  .name { min-width: 0; align-self: stretch; }
  @media (hover: hover) { .movable { cursor: grab; } }
  .sections section { background: var(--bg); }
  .sections section:focus { outline: none; }
  .fold { display: grid; place-items: center; width: 24px; height: 24px; margin: 0 -4px 0 -3px; border-radius: 6px; color: var(--muted); }
  .up { rotate: 180deg; }
  .fold:hover { background: var(--bg-hover); }
  @media (hover: none) { .fold { position: relative; } .fold::after { content: ''; position: absolute; inset: -9px -8px; } }
  .fold :global(svg) { transition: transform 0.12s; }
  .folded :global(svg) { transform: rotate(-90deg); }
  .section-form { margin: 4px 0; }
  .members { display: flex; align-items: center; margin-left: 6px; padding: 2px; }
  .members :global(.avatar) { margin-left: -6px; box-shadow: 0 0 0 2px var(--bg); }
  .inside { margin-top: 6px; font-size: 13.5px; }
  .completed, .archived { max-width: 760px; }
  .archived { margin-top: 8px; }
  .archived .hint { display: flex; align-items: center; gap: 7px; padding: 6px 2px; font-size: 13.5px; color: var(--muted); }
  .archived .hint:hover { color: var(--accent); }
  .archived section { width: auto; max-height: none; padding: 0; background: none; }
  .board .archived { flex: none; max-height: 45%; overflow-y: auto; }

  .banner { padding-top: 22px; }
  .badge { position: relative; width: max-content; margin: -56px 0 6px -3px; font-size: 44px; line-height: 1.15; }
  .board { --edge: 28px; max-width: none; padding-right: 0; display: flex; flex-direction: column; padding-bottom: 6px; height: 100%; }
  .board.banner { height: calc(100% - 132px); }
  .board header { padding-right: 28px; }
  /* Columns move all the way to the side of the page. */
  .board .groups { display: flex; align-items: flex-start; gap: 14px; overflow-x: auto; flex: 1 0 0; min-height: min(420px, 70dvh); margin-left: calc(-1 * var(--edge)); padding: 0 var(--edge) 14px; }
  /* What to do first is right below, instead of at the bottom. */
  .bare .groups { flex: none; min-height: 0; }
  /* Only for swiping. While dragging it would follow a section that moves. */
  @media (hover: none) { :global(:root:not([data-dragging])) .board .groups { scroll-snap-type: x proximity; scroll-padding-inline: var(--edge); } }
  .board .sections { display: flex; align-items: flex-start; gap: 14px; flex: none; height: 100%; }
  .board section { display: flex; flex-direction: column; max-height: 100%; width: 290px; flex: none; background: var(--bg-column); border-radius: 12px; padding: 6px 10px; margin: 0; scroll-snap-align: start; }
  .board .section-title { flex: none; }
  /* Every column scrolls by itself, so that its name and the button stay in reach. */
  .column { display: flex; flex-direction: column; flex: 0 1 auto; min-height: 0; margin-inline: -10px; padding-inline: 10px; overflow-y: auto; scrollbar-width: thin; scroll-padding-bottom: 54px; overscroll-behavior-x: auto; }
  .column .adding:not(:has(:global(form))) { position: sticky; bottom: 0; background: var(--bg-column); }
  .column > :global(*) { flex: none; }
  /* Tasks can be dropped all the way down. Changing `display` for this would take long with a lot of tasks. */
  :global([data-dragging]) .fill { flex-grow: 1; }
  :global([data-dragging]) .board section:has(.fill) { height: 100%; }
  :global([data-dragging]) .fill > :global(.list) { flex: 1 0 auto; }
  /* Including the space between columns, or it would jump back when letting go there. */
  :global([data-dragging]) .column, :global([data-dragging]) .column > :global(.list) { margin-inline: -17px; padding-inline: 17px; }
  /* What a task is about to be dropped on. */
  .section-title:global([data-over]) { border-radius: 8px; background: color-mix(in srgb, var(--accent) 14%, var(--bg)); outline: 2px dashed color-mix(in srgb, var(--accent) 65%, transparent); outline-offset: -2px; }
  @media print { .board, .board .groups, .board .sections { height: auto !important; } .board .groups, .board .sections { flex-wrap: wrap; } .board section { max-height: none; } .column { overflow: visible; } }
  .board .new { background: none; }
  .new button { display: flex; align-items: center; gap: 8px; color: var(--muted); padding: 10px 4px; }
  .new button:hover { color: var(--accent); }
  @media (max-width: 760px) { .members { display: none; } .banner { padding-top: 14px; } .badge { margin-top: -44px; font-size: 38px; } .board.banner { height: calc(100% - 92px); } .board { --edge: 16px; } .board header { padding-right: 16px; } .board section { width: min(290px, 84vw); } }
  /* These stay together, and move below a name that doesn't fit next to them. */
  @media (max-width: 760px) { header { flex-wrap: wrap; row-gap: 4px; } .page > header h1 { flex: 1 1 auto; max-width: 100%; } }
</style>
