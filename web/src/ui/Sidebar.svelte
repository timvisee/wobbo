<script lang="ts">
  import { onContextMenu } from '../lib/context-menu'
  import { addDays } from '../lib/dates'
  import { askFirst } from '../lib/question.svelte'
  import { keep } from '../lib/keep'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { isFlexible } from '../lib/chores'
  import { tick } from 'svelte'
  import { isLost, toContent } from '../lib/focus'
  import { fromAction } from 'svelte/attachments'
  import { dndzone, type DndEvent } from 'svelte-dnd-action'
  import { go, route } from '../lib/router.svelte'
  import { dropPlace, realClicks } from '../lib/dragging'
  import { archiveProject, type TaskInput, confirmDeleteLabel, confirmDeleteProject, confirmLeaveProject, reorderProjects, saveLabel, updateProject } from '../lib/actions'
  import { usualMode } from '../lib/appearance.svelte'
  import { settings, updateSettings, uses } from '../lib/settings.svelte'
  import { activeProjects, allLabels, availableTasks, inbox, isShared, labelSettings, openTasks, remembered, store, waitingTasks } from '../lib/store.svelte'
  import { request, setDragging } from '../lib/sync.svelte'
  import { forPage } from '../lib/view.svelte'
  import { chooseTheme, theme, labelColor } from '../lib/theme.svelte'
  import { announce } from '../lib/toasts.svelte'
  import { hint, lettersWork } from '../lib/shortcuts.svelte'
  import type { Project } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import DemoPill from './DemoPill.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import ProjectMark from './ProjectMark.svelte'
  import Popover from './Popover.svelte'
  import Notices from './Notices.svelte'
  import LabelDialog from './LabelDialog.svelte'
  import Lazy from './Lazy.svelte'
  import ProjectDialog from './ProjectDialog.svelte'

  const ShareDialog = () => import('./ShareDialog.svelte')
  const LookDialog = () => import('./LookDialog.svelte')

  let { onadd, onsearch, onhelp, onhide, onleave }: { /** With what it starts with, if not for the page that is open. */ onadd: (defaults?: TaskInput) => void; onsearch: () => void; onhelp: () => void; onhide: () => void; /** Something else opens. */ onleave: () => void } = $props()

  let creating = $state(false)
  const shownLists = { archived: remembered<'yes' | 'no'>('show-archived', 'no'), unused: remembered<'yes' | 'no'>('show-unused', 'no') }
  const showArchived = $derived(shownLists.archived.value === 'yes')

  const open = $derived(availableTasks())
  const mine = $derived(open.filter((task) => task.assignee_id === store.user?.id).length)
  const waiting = $derived(waitingTasks().length)
  const counts = $derived.by(() => {
    const counts: Record<string, number> = {}
    for (const task of open) if (!task.parent_id) counts[task.project_id] = (counts[task.project_id] ?? 0) + 1
    return counts
  })
  const pages = $derived<[string, string, IconName, number][]>([
    ['Inbox', '/inbox', 'inbox', counts[inbox().id] ?? 0],
    ['Today', '/today', 'today', forPage('today', open).filter((task) => task.due_date && task.due_date <= store.today && !isFlexible(task)).length],
    ['Upcoming', '/upcoming', 'upcoming', 0],
    ...(mine || store.projects.some(({ id }) => isShared(id)) ? [['Assigned to me', '/assigned', 'user', mine] as [string, string, IconName, number]] : []),
    ...(waiting || route.path === '/waiting' ? [['Waiting', '/waiting', 'wait', waiting] as [string, string, IconName, number]] : []),
    ['Completed', '/completed', 'done', 0],
    ...(uses('statistics') ? [['Statistics', '/statistics', 'chart', 0] as [string, string, IconName, number]] : []),
    ['Trash', '/trash', 'trash', 0],
  ])
  const own = $derived(activeProjects().filter((project) => !project.is_inbox))
  const favorites = $derived(own.filter((project) => project.favorite))
  const projects = $derived(own.filter((project) => !project.favorite))
  const archived = $derived(store.projects.filter((project) => project.archived))

  let items = $state.raw<Project[]>([])
  let dragging = false
  $effect.pre(() => {
    const next = projects
    if (!dragging) items = next
  })
  function onconsider({ detail }: CustomEvent<DndEvent<Project>>) {
    dragging = true
    setDragging(true)
    items = detail.items
  }
  function onfinalize({ detail }: CustomEvent<DndEvent<Project>>) {
    dragging = false
    setDragging(false)
    items = detail.items
    reorderProjects(items)
  }

  /** Move a project up or down with the keyboard. */
  function onkeydown(event: KeyboardEvent) {
    if (!event.altKey || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return
    const link = (event.target as Element).closest('a')
    const index = items.findIndex(({ id }) => link?.pathname === `/project/${id}`)
    const to = index + (event.key === 'ArrowUp' ? -1 : 1)
    event.preventDefault()
    event.stopPropagation()
    if (index < 0) return
    if (to < 0 || to >= items.length) return announce(to < 0 ? 'Already at the top' : 'Already at the bottom')
    const next = [...items]
    next.splice(to, 0, ...next.splice(index, 1))
    reorderProjects(next)
    announce(`Moved to ${to + 1} of ${next.length}`)
    tick().then(() => link?.focus())
  }

  const favoriteLabels = $derived(allLabels().filter((label) => labelSettings(label)?.favorite))
  const labels = $derived(allLabels().filter((label) => !labelSettings(label)?.favorite))
  /** The others only make the list longer. */
  const usedLabels = $derived(new Set(openTasks().flatMap((task) => task.labels)))
  const isUnused = (label: string) => !usedLabels.has(label) && route.path !== labelPath(label)
  const unusedLabels = $derived(labels.filter(isUnused))
  const showUnused = $derived(shownLists.unused.value === 'yes')
  let creatingLabel = $state(false)
  /** For links to the page that is open. */
  const here = (active: boolean) => ({ class: active ? 'active' : undefined, 'aria-current': active ? ('page' as const) : undefined })
  const labelPath = (label: string) => `/label/${encodeURIComponent(label)}`

  // The menu of a page, project or label. Everything in it can be done elsewhere too.
  interface About { page?: string; project?: Project; label?: string }
  let menu = $state.raw<About & { at?: { x: number; y: number }; shown: string }>()
  let dialog = $state.raw<{ kind: 'edit' | 'share' | 'look' | 'label'; project?: Project; label?: string }>()
  /** The pages that have one. */
  const hasMenu = (path: string) => ['/inbox', '/today', '/upcoming', '/trash'].includes(path)
  const keyOf = ({ page, project, label }: About) => page ?? project?.id ?? `@${label}`
  /** Pressing the button again closes it, which already happens by itself. */
  let closing = ''
  const press = (about: About) => () => (closing = menu && keyOf(menu) === keyOf(about) ? keyOf(about) : '')
  const openFrom = (about: About) => (event: MouseEvent) => {
    event.preventDefault()
    if (closing) return void (closing = '')
    const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect()
    menu = { at: { x: left, y: bottom }, shown: keyOf(about), ...about }
  }
  const openMenu = (about: About) => onContextMenu((at) => (menu = { at, shown: '', ...about }))

  /** Stays on the page of a label under its new name. */
  let renaming = ''
  const renamed = (name: string) => {
    if (name !== renaming && route.path === labelPath(renaming)) go(labelPath(name), true)
  }
  async function emptyTrash() {
    if (await askFirst({ title: 'Empty the trash?', text: 'Everything in it is deleted for good, also what others deleted in projects you share. This can’t be undone.', button: 'Empty trash', danger: true })) await request('DELETE', '/trash')
  }
  async function removeLabel(label: string) {
    if ((await confirmDeleteLabel(label)) && route.path === labelPath(label)) go('/today')
  }

  const logout = () => {
    // For the sign in page.
    keep('signed-out', store.user?.has_sso ? 'sso' : 'yes', sessionStorage)
    return request('POST', '/auth/logout')
  }

  /** Keep the focus on what moved to another list. */
  async function follow(path: string) {
    await tick()
    if (!isLost()) return
    const link = [...document.querySelectorAll<HTMLAnchorElement>('aside a')].find((link) => link.pathname === path)
    if (link) link.focus()
    else toContent()
  }
</script>

{#snippet more(about: About, name: string)}
  <!-- For the mouse. With the keyboard, the menu key does the same. -->
  <button type="button" class={['icon-btn more', { open: menu?.shown === keyOf(about) }]} tabindex="-1" title="More" aria-label="More for {name}" onpointerdown={press(about)} onclick={openFrom(about)}><Icon name="more" size={16} /></button>
{/snippet}

{#snippet projectLink(project: Project)}
  <div class="item"><a href="/project/{project.id}" {...here(route.path === `/project/${project.id}`)} draggable="false" data-drop={project.archived ? undefined : dropPlace(project.id)} oncontextmenu={openMenu({ project })}>
    <ProjectMark {project} />
    <span class="grow truncate">{project.name}</span>
    {#if isShared(project.id)}<span class="muted"><Icon name="users" size={14} /></span>{/if}
    <span class="count">{counts[project.id] ?? ''}</span>
  </a>{@render more({ project }, project.name)}</div>
{/snippet}

{#snippet labelLink(label: string)}
  <div class="item"><a href={labelPath(label)} {...here(route.path === labelPath(label))} oncontextmenu={openMenu({ label })}>
    <span class="label" style:color={labelColor(label)}><Icon name="label" size={16} /></span><span class="truncate">{label}</span>
  </a>{@render more({ label }, label)}</div>
{/snippet}

<nav aria-label="Main">
  {#if store.user!.demo_until}<DemoPill until={store.user!.demo_until} />{/if}
  <div class="top row">
    <Popover class="account">
      {#snippet button()}<Avatar id={store.user!.id} name={store.user!.name} size={26} /><strong class="truncate">{store.user!.name}</strong><Icon name="down" size={14} />{/snippet}
      {#snippet children(close)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="menu" onclick={close}>
          <a href="/activity"><Icon name="clock" size={16} />Activity</a>
          {#if uses('templates')}<a href="/settings/templates"><Icon name="template" size={16} />Templates</a>{/if}
          <a href="/settings"><Icon name="settings" size={16} />Settings</a>
          {#if store.user!.is_admin}<a href="/admin"><Icon name="shield" size={16} />Administration</a>{/if}
          <button type="button" onclick={onhelp}><Icon name="help" size={16} />Tips and shortcuts</button>
          <hr />
          {#each [['system', 'Automatic theme'], ['light', 'Light theme'], ['dark', 'Dark theme']] as const as [value, name]}
            <button type="button" aria-pressed={theme.value === value} onclick={() => chooseTheme(value)}>{name}{#if theme.value === value}<span class="end"><Icon name="check" size={16} /></span>{/if}</button>
          {/each}
          {#if usualMode() === 'light'}<button type="button" aria-pressed={settings().dark_sidebar} onclick={() => updateSettings({ dark_sidebar: !settings().dark_sidebar })}>Dark sidebar{#if settings().dark_sidebar}<span class="end"><Icon name="check" size={16} /></span>{/if}</button>{/if}
          <hr />
          <button type="button" onclick={logout}><Icon name="logout" size={16} />Sign out</button>
        </div>
      {/snippet}
    </Popover>
    <span class="grow"></span>
    <Notices onopen={onleave} />
    <button type="button" class="icon-btn" title={hint('Search', '/')} aria-label="Search" onclick={onsearch}><Icon name="search" /></button>
    <button type="button" class="icon-btn hide" title={hint('Hide sidebar', 'm')} aria-label="Hide sidebar" onclick={onhide}><Icon name="sidebar" /></button>
  </div>
  <div class="adding">
  <button type="button" class="add" title={hint('Add task', 'q')} onclick={() => onadd()}><span><Icon name="plus" size={16} /></span>Add task{#if lettersWork()}<kbd>q</kbd>{/if}</button>
  {#if uses('templates')}<button type="button" class="icon-btn" title="Add from a template" aria-label="Add from a template" onclick={() => (templateDialog.open = { use: true })}><Icon name="template" size={17} /></button>{/if}
  </div>

  {#each pages as [name, path, icon, count] (path)}
    <div class="item"><a href={path} {...here(route.path === path || (route.path === '/' && path === `/${settings().home}`))} oncontextmenu={hasMenu(path) ? openMenu({ page: path }) : undefined} data-drop={path === '/inbox' ? dropPlace(inbox().id) : undefined}>
      <Icon name={icon} /><span class="grow">{name}</span><span class="count">{count || ''}</span>
    </a>{#if hasMenu(path)}{@render more({ page: path }, name)}{/if}</div>
  {/each}

  {#if favorites.length || favoriteLabels.length}
    <h2>Favorites</h2>
    {#each favorites as project (project.id)}{@render projectLink(project)}{/each}
    {#each favoriteLabels as label (label)}{@render labelLink(label)}{/each}
  {/if}

  <div class="row heading">
    <h2 class="grow">Projects</h2>
    <button type="button" class="icon-btn" title="New project" aria-label="New project" onclick={() => (creating = true)}><Icon name="plus" size={16} /></button>
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="projects" {onkeydown} {@attach realClicks}
    {@attach fromAction(dndzone, () => ({ items, type: 'project', flipDurationMs: 0, zoneItemTabIndex: -1, zoneTabIndex: -1, dropTargetStyle: {}, delayTouchStart: 250 }))}
    {onconsider} {onfinalize}>
    {#each items as project (project.id)}<div>{@render projectLink(project)}</div>{/each}
  </div>
  {#if !own.length}<button type="button" class="hint" onclick={() => (creating = true)}>Create your first project</button>{/if}
  {#if archived.length}
    <button type="button" class="hint" aria-expanded={showArchived} onclick={() => (shownLists.archived.value = showArchived ? 'no' : 'yes')}>{showArchived ? 'Hide' : 'Show'} archived ({archived.length})</button>
    {#if showArchived}{#each archived as project (project.id)}{@render projectLink(project)}{/each}{/if}
  {/if}

  {#if allLabels().length}
    <div class="row heading">
      <h2 class="grow"><a class="all" href="/settings/labels" title="Manage labels">Labels</a></h2>
      <button type="button" class="icon-btn" title="New label" aria-label="New label" onclick={() => (creatingLabel = true)}><Icon name="plus" size={16} /></button>
    </div>
    {#each labels as label (label)}{#if !isUnused(label)}{@render labelLink(label)}{/if}{/each}
    {#if unusedLabels.length}
      <button type="button" class="hint" aria-expanded={showUnused} title="Labels without open tasks" onclick={() => (shownLists.unused.value = showUnused ? 'no' : 'yes')}>{showUnused ? 'Hide' : 'Show'} unused ({unusedLabels.length})</button>
      {#if showUnused}{#each unusedLabels as label (label)}{@render labelLink(label)}{/each}{/if}
    {/if}
  {/if}
</nav>
{#if creatingLabel}<LabelDialog onclose={() => (creatingLabel = false)} onsaved={() => (shownLists.unused.value = 'yes')} />{/if}
{#if creating}<ProjectDialog onclose={() => (creating = false)} />{/if}

{#if menu}
  {#key menu}
    <Popover hidden bind:open={() => true, (open) => { if (!open) menu = undefined }} at={menu.at} label={menu.project?.name ?? menu.label ?? pages.find(([, path]) => path === menu?.page)?.[0]}>
      {#snippet button()}{/snippet}
      {#snippet children(close)}
        {const { project, label, page } = $derived(menu ?? ({} as About))}
        <div class="menu">
          {#if page}
            {#if page === '/trash'}<button type="button" class="danger" onclick={() => { close(); void emptyTrash() }}><Icon name="trash" size={16} />Empty trash…</button>
            {:else}
              <button type="button" onclick={() => { close(); onadd(page === '/inbox' ? { project_id: inbox().id } : page === '/today' ? { due_date: store.today } : { due_date: addDays(store.today, 1) }) }}><Icon name="plus" size={16} />Add task{page === '/today' ? ' for today' : page === '/upcoming' ? ' for tomorrow' : ''}</button>
              {#if page === '/today' && uses('plan')}<a href="/plan" onclick={close}><Icon name="sun" size={16} />Plan my day</a>{/if}
              {#if settings().home !== page.slice(1)}<button type="button" onclick={() => { close(); updateSettings({ home: page.slice(1) as 'today' }) }}><Icon name="home" size={16} />Use as start page</button>{/if}
            {/if}
          {:else if project}
            {const owner = $derived(project.owner_id === store.user?.id)}
            {#if !project.archived}<button type="button" onclick={() => { close(); onadd({ project_id: project.id }) }}><Icon name="plus" size={16} />Add task</button>{/if}
            <button type="button" onclick={() => { close(); dialog = { kind: 'edit', project } }}><Icon name="edit" size={16} />Rename or edit…</button>
            <button type="button" onclick={() => { close(); updateProject(project, { favorite: !project.favorite }); void follow(`/project/${project.id}`) }}><Icon name="star" size={16} fill={project.favorite} />{project.favorite ? 'Remove from favorites' : 'Add to favorites'}</button>
            <button type="button" onclick={() => { close(); dialog = { kind: 'share', project } }}><Icon name="users" size={16} />{owner ? 'Share…' : 'People…'}</button>
            <button type="button" onclick={() => { close(); dialog = { kind: 'look', project } }}><Icon name="palette" size={16} />Look…</button>
            {#if owner}
              <button type="button" onclick={() => { close(); archiveProject(project, !project.archived); void follow(`/project/${project.id}`) }}><Icon name="archive" size={16} />{project.archived ? 'Unarchive' : 'Archive'}</button>
              <hr />
              <button type="button" class="danger" onclick={() => { close(); void confirmDeleteProject(project) }}><Icon name="trash" size={16} />Delete</button>
            {:else}
              <hr />
              <button type="button" class="danger" onclick={() => { close(); void confirmLeaveProject(project) }}><Icon name="logout" size={16} />Leave</button>
            {/if}
          {:else if label}
            {const saved = $derived(labelSettings(label))}
            <button type="button" onclick={() => { close(); onadd({ labels: [label] }) }}><Icon name="plus" size={16} />Add task</button>
            <button type="button" onclick={() => { close(); renaming = label; dialog = { kind: 'label', label } }}><Icon name="edit" size={16} />Rename or edit…</button>
            <button type="button" onclick={() => { close(); saveLabel({ name: label, color: saved?.color ?? 'gray', favorite: !saved?.favorite }, label); void follow(`/label/${encodeURIComponent(label)}`) }}><Icon name="star" size={16} fill={saved?.favorite} />{saved?.favorite ? 'Remove from favorites' : 'Add to favorites'}</button>
            <hr />
            <button type="button" class="danger" onclick={() => { close(); void removeLabel(label) }}><Icon name="trash" size={16} />Delete</button>
          {/if}
        </div>
      {/snippet}
    </Popover>
  {/key}
{/if}
{#if dialog?.kind === 'edit'}<ProjectDialog project={dialog.project} onclose={() => (dialog = undefined)} />
{:else if dialog?.kind === 'label'}<LabelDialog name={dialog.label} onclose={() => (dialog = undefined)} onsaved={renamed} />
{:else if dialog?.kind === 'share'}<Lazy load={ShareDialog} dialog project={dialog.project!} onclose={() => (dialog = undefined)} />
{:else if dialog?.kind === 'look'}<Lazy load={LookDialog} dialog project={dialog.project!} onclose={() => (dialog = undefined)} />{/if}

<style>
  /* Holding one is for dragging it. */
  .projects a { -webkit-touch-callout: none; }
  nav { display: flex; flex-direction: column; padding: 10px 10px 30px; font-size: 14.5px; }
  a { display: flex; align-items: center; gap: 10px; padding: 6px 9px; border-radius: 8px; min-width: 0; }
  .item { position: relative; }
  .item:hover a { background: var(--bg-hover); }
  .item a.active { background: var(--accent-soft); }
  /* In the place of the number, as long as the mouse is there. */
  .more { position: absolute; right: 5px; top: 50%; translate: 0 -50%; width: 26px; height: 26px; opacity: 0; pointer-events: none; }
  @media (hover: hover) {
    .item:hover .more, .more.open { opacity: 1; pointer-events: auto; }
    .item:hover:has(.more) .count, .item:has(.more.open) .count { visibility: hidden; }
  }
  a:global([data-over]) { background: color-mix(in srgb, var(--accent) 14%, var(--bg-side)); outline: 2px dashed color-mix(in srgb, var(--accent) 65%, transparent); outline-offset: -2px; }
  a.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  a.all { display: inline; padding: 0; }
  a.all:hover { background: none; color: var(--text); }
  .label { display: grid; place-items: center; flex: none; width: 18px; }
  .top { padding: 2px 0 6px; }
  .top :global(.account) { display: flex; align-items: center; gap: 8px; min-width: 0; padding: 4px 7px; border-radius: 8px; }
  .top :global(.account:hover) { background: var(--bg-hover); }
  .adding { display: flex; align-items: center; gap: 2px; margin-bottom: 6px; }
  .adding .icon-btn { color: var(--accent); }
  .add { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 8px 9px; border-radius: 8px; color: var(--accent); font-weight: 700; }
  .add:hover { background: var(--bg-hover); }
  .add span { display: grid; place-items: center; width: 22px; height: 22px; margin: 0 -2px; border-radius: 50%; background: var(--accent); color: var(--on-accent); }
  .add kbd { margin-left: auto; padding: 0 6px; border: 1px solid var(--line); border-radius: 5px; color: var(--muted); font: 12px ui-monospace, monospace; }
  @media (hover: none), (max-width: 760px) { .add kbd { display: none; } }
  @media (max-width: 760px) { .hide { display: none; } }
  @media (max-width: 760px) { a { padding-block: 9px; } }
  .count { color: var(--muted); font-size: 12.5px; font-weight: 400; font-variant-numeric: tabular-nums; }
  h2 { font-size: 13px; color: var(--muted); padding: 18px 9px 5px; }
  .heading { align-items: flex-end; }
  .projects { min-height: 4px; }
  .projects > div:focus { outline: none; }
  .hint { padding: 6px 9px; color: var(--muted); font-size: 13px; }
  .hint:hover { color: var(--accent); }
</style>
