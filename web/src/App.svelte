<script lang="ts">
  import { untrack } from 'svelte'
  import { go, onLinkClick, openTask, route } from './lib/router.svelte'
  import { inbox, openTasks, project, remembered, serverName, store, waitingTasks } from './lib/store.svelte'
  import { tintOf } from './lib/looks'
  import { keepImages, lookOf } from './lib/looks.svelte'
  import { onTaskKey } from './lib/keys'
  import { applySettings, settings, shareTimezone } from './lib/settings.svelte'
  import { startReminders } from './lib/reminders.svelte'
  import { confirmDeleteLabel } from './lib/actions'
  import { clearSelection } from './lib/selection.svelte'
  import { connection, start } from './lib/sync.svelte'
  import { templateDialog } from './lib/template-actions.svelte'
  import { toast } from './lib/toasts.svelte'
  import CompletedTask from './ui/CompletedTask.svelte'
  import CompletedList from './ui/CompletedList.svelte'
  import ConnectionStatus from './ui/ConnectionStatus.svelte'
  import Icon from './ui/Icon.svelte'
  import Lazy from './ui/Lazy.svelte'
  import LabelDialog from './ui/LabelDialog.svelte'
  import TabBar from './ui/TabBar.svelte'
  import Modal, { dialogs } from './ui/Modal.svelte'
  import Search from './ui/Search.svelte'
  import SelectionBar from './ui/SelectionBar.svelte'
  import Sidebar from './ui/Sidebar.svelte'
  import TaskDetail from './ui/TaskDetail.svelte'
  import TaskEditor, { type Defaults } from './ui/TaskEditor.svelte'
  import Toasts from './ui/Toasts.svelte'
  import Maintenance from './ui/Maintenance.svelte'
  import ProjectView from './views/ProjectView.svelte'
  import TaskQuery from './views/TaskQuery.svelte'
  import Today from './views/Today.svelte'
  import Upcoming from './views/Upcoming.svelte'
  import Welcome from './views/Welcome.svelte'
  import Loading from './ui/Loading.svelte'

  // Not needed to start.
  const Activity = () => import('./views/Activity.svelte')
  const AcceptInvite = () => import('./views/AcceptInvite.svelte')
  const Admin = () => import('./views/Admin.svelte')
  const Help = () => import('./ui/Help.svelte')
  const Plan = () => import('./views/Plan.svelte')
  const Settings = () => import('./views/Settings.svelte')
  const Statistics = () => import('./views/Statistics.svelte')
  const TemplateDialogs = () => import('./ui/TemplateDialogs.svelte')
  const Trash = () => import('./views/Trash.svelte')

  startReminders()

  let failed = $state('')
  start()
    .then(() => {
      // Connecting an account from the settings failed.
      const error = new URLSearchParams(location.search).get('sso_error')
      if (store.user && error) {
        toast(error, { error: true })
        go('/settings/account', true)
      }
    })
    .catch((error: Error) => (failed = error.message))

  let overlay = $state<'add' | 'search' | 'help' | null>(null)
  /** What was typed in the search, to add as a task. */
  let typed = $state('')
  let menuOpen = $state(false)
  let editingLabel = $state(false)
  const sidebar = remembered<'shown' | 'hidden'>('sidebar', 'shown')
  const toggleSidebar = () => (sidebar.value = sidebar.value === 'shown' ? 'hidden' : 'shown')

  const page = $derived(route.path.split('/')[1] || settings().home)
  const param = $derived.by(() => {
    const text = route.path.split('/')[2] ?? ''
    try {
      return decodeURIComponent(text)
    } catch {
      return text // A percent sign that means just that.
    }
  })
  const task = $derived(route.task ? store.tasks.find(({ id }) => id === route.task) : undefined)
  const current = $derived(page === 'project' ? project(param) : undefined)

  // Pictures for when the connection goes away.
  const pictures = $derived(store.projects.map(({ look }) => look?.image ?? '').join())
  $effect(() => {
    void pictures
    if (connection.loaded) untrack(keepImages)
  })
  const look = $derived(page === 'inbox' && store.user ? lookOf(inbox()) : current ? lookOf(current) : null)

  // Before anything shows a time.
  $effect.pre(applySettings)
  // Once per visit, or two open devices could keep correcting each other.
  const signedIn = $derived(!!store.user)
  $effect(() => {
    if (!signedIn) return
    sessionStorage.removeItem('signed-out')
    untrack(shareTimezone)
  })
  $effect(() => {
    void route.path
    menuOpen = false
    shown = undefined
    clearSelection()
  })
  // The open task was completed, deleted or is no longer shared. Otherwise it is
  // a link to one that we don't have, or not yet.
  let shown: string | undefined
  let elsewhere = $state<string>()
  $effect(() => {
    if (task) {
      // What we have may be outdated until then.
      if (connection.loaded) shown = task.id
      elsewhere = undefined
    } else if (!store.user || !route.task) {
      elsewhere = undefined
    } else if (shown === route.task) {
      untrack(() => openTask(null))
    } else if (connection.loaded || !connection.online) {
      elsewhere = route.task
    }
  })
  $effect(() => {
    const names: Record<string, string> = {
      inbox: 'Inbox', upcoming: 'Upcoming', assigned: 'Assigned to me', waiting: 'Waiting', completed: 'Completed', trash: 'Trash', activity: 'Activity', statistics: 'Statistics', plan: 'Plan my day', settings: 'Settings', admin: 'Administration', label: `@${param}`,
    }
    const name = store.user ? (current?.name ?? names[page] ?? 'Today') : undefined
    document.title = name ? `${name} · ${serverName()}` : serverName()
  })

  // Quick add starts from what is on screen.
  const defaults = $derived.by<Defaults>(() => {
    if (page === 'project' && current) return { project_id: current.id }
    if (page === 'today' || page === 'plan') return { due_date: store.today }
    if (page === 'label') return { labels: [param] }
    return {}
  })

  function closeMenu() {
    menuOpen = false
    document.querySelector<HTMLElement>('nav [aria-label="Open menu"]')?.focus()
  }

  let chord = 0
  function onkeydown(event: KeyboardEvent) {
    if (!store.user || event.defaultPrevented) return
    if (event.key === 'Escape' && menuOpen && !document.querySelector('dialog[open], [popover]:popover-open:not([role=status])')) {
      closeMenu()
      return
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault()
      if (!document.querySelector('dialog[open]')) overlay = 'search'
      return
    }
    if (event.ctrlKey || event.metaKey) return
    if (event.altKey && !event.key.startsWith('Arrow')) return
    if ((event.target as Element).closest('input, textarea, select, dialog, [popover]')) return
    const afterG = Date.now() - chord < 1000
    chord = 0
    const actions: Record<string, () => void> = afterG
      ? { i: () => go('/inbox'), t: () => go('/today'), u: () => go('/upcoming'), p: () => go('/plan'), s: () => go('/settings') }
      : {
          q: () => (overlay = 'add'),
          '/': () => (overlay = 'search'),
          '?': () => (overlay = 'help'),
          m: toggleSidebar,
          g: () => (chord = Date.now()),
        }
    if (!afterG && onTaskKey(event)) return
    if (actions[event.key]) {
      event.preventDefault()
      actions[event.key]()
    }
  }
  const close = () => {
    overlay = null
    typed = ''
  }
  /** What someone was typing when the session ended. */
  let interrupted: { user?: string; text: string } | undefined
  let latest: string | undefined
  $effect(() => {
    const id = store.user?.id
    if (!id) return
    latest = id
    if (!interrupted) return
    const { user, text } = interrupted
    interrupted = undefined
    typed = user === id ? text : ''
    overlay = user === id ? 'add' : null
  })
  const onunfinished = (text: string) => {
    if (!store.user) return void (interrupted = { user: latest, text })
    toast('That task wasn’t added', { action: { label: 'Continue', run: () => { typed = text; overlay = 'add' } } })
  }
</script>

<svelte:window {onkeydown} />
<svelte:document onclick={onLinkClick} />

{#if failed}
  <p class="failed">{failed}. <button type="button" class="link" onclick={() => location.reload()}>Try again</button></p>
{:else if store.ready && page === 'reset' && param}
  <Welcome />
{:else if store.ready && !store.user && store.auth}
  <Welcome />
{:else if store.ready && store.user}
  <div class={['app', { wide: sidebar.value === 'hidden' }]}>
    <aside class={{ open: menuOpen }} {@attach (element) => { if (menuOpen) element.querySelector<HTMLElement>('a.active, a')?.focus() }}>
      <Sidebar onadd={() => { menuOpen = false; overlay = 'add' }} onsearch={() => { menuOpen = false; overlay = 'search' }} onhelp={() => (overlay = 'help')} onhide={toggleSidebar} />
    </aside>
    {#if menuOpen}<button type="button" class="backdrop" aria-label="Close menu" onclick={closeMenu}></button>{/if}
    <main {...tintOf(look)}>
      {#if sidebar.value === 'hidden'}
        <button type="button" class="icon-btn show" aria-label="Show sidebar" title="Show sidebar (m)" onclick={toggleSidebar}><Icon name="sidebar" /></button>
      {/if}
      <ConnectionStatus />
      {#if page === 'today'}
        <Today onadd={() => (overlay = 'add')} />
      {:else if page === 'inbox'}
        <ProjectView project={inbox()} />
      {:else if page === 'plan'}
        <Lazy load={Plan} />
      {:else if page === 'upcoming'}
        <Upcoming />
      {:else if current}
        {#key current.id}<ProjectView project={current} />{/key}
      {:else if page === 'label'}
        <TaskQuery page="label" title="@{param}" tasks={openTasks().filter((task) => task.labels.includes(param))} defaults={{ labels: [param] }} icon="label" empty="No open tasks have this label. Type @{param} when adding a task to use it.">
          {#snippet actions()}
            <button type="button" class="icon-btn" title="Edit label" aria-label="Edit label" onclick={() => (editingLabel = true)}><Icon name="edit" /></button>
            <button type="button" class="icon-btn" title="Delete label" aria-label="Delete label" onclick={() => confirmDeleteLabel(param) && go('/', true)}><Icon name="trash" /></button>
          {/snippet}
        </TaskQuery>
        {#if editingLabel}<LabelDialog name={param} onclose={() => (editingLabel = false)} onsaved={(name) => go(`/label/${encodeURIComponent(name)}`, true)} />{/if}
      {:else if page === 'assigned'}
        <TaskQuery page="assigned" title="Assigned to me" tasks={openTasks().filter((task) => task.assignee_id === store.user?.id)} icon="user" empty="Tasks that others assign to you in shared projects show up here." />
      {:else if page === 'waiting'}
        <TaskQuery page="waiting" title="Waiting" tasks={waitingTasks()} icon="wait" empty="Choose “Wait until…” in the menu of a task to hide it until a day, or until another task is done. It’s listed here until then." />
      {:else if page === 'completed'}
        <div class="page"><header><h1>Completed</h1></header><CompletedList /></div>
      {:else if page === 'trash'}
        <Lazy load={Trash} />
      {:else if page === 'activity'}
        {#key param}<Lazy load={Activity} projectId={param} />{/key}
      {:else if page === 'settings'}
        <Lazy load={Settings} tab={param} />
      {:else if page === 'statistics'}
        <Lazy load={Statistics} />
      {:else if page === 'admin' && store.user.is_admin}
        <Lazy load={Admin} tab={param} />
      {:else if page === 'invite'}
        <Lazy load={AcceptInvite} token={param} />
      {:else}
        <div class="page"><header><h1>Not found</h1></header><p>This page doesn't exist, or you have no access to it. <a href="/today">Go to today</a></p></div>
      {/if}
      <SelectionBar />
    </main>
    <TabBar {menuOpen} onmenu={() => (menuOpen = !menuOpen)} onadd={() => (overlay = 'add')} onsearch={() => (overlay = 'search')} />
  </div>

  {#if task}{#key task.id}<TaskDetail {task} />{/key}{/if}
  {#if elsewhere}{#key elsewhere}<CompletedTask id={elsewhere} />{/key}{/if}
  {#if templateDialog.open}<Lazy load={TemplateDialogs} dialog onclose={() => (templateDialog.open = null)} />{/if}
  {#if overlay === 'add'}
    <Modal title="Add task" bare width={560} onclose={close}><TaskEditor defaults={{ ...defaults, text: typed }} onclose={close} {onunfinished} plain /></Modal>
  {:else if overlay === 'search'}
    <Search onclose={close} onadd={(text) => { typed = text; overlay = 'add' }} />
  {:else if overlay === 'help'}
    <Lazy load={Help} dialog onclose={close} />
  {/if}
{:else if !store.ready}
  <div class="start"><Loading /></div>
{/if}
{#if store.user && connection.closed && !store.user.is_admin}<Maintenance />{/if}
{#if !dialogs.length}<Toasts />{/if}

<style>
  .app { display: grid; grid-template-columns: 272px 1fr; height: 100dvh; }
  aside { background: var(--bg-side); overflow-y: auto; }
  main { background: var(--bg); overflow-y: auto; min-width: 0; position: relative; }
  .wide { grid-template-columns: 1fr; }
  .wide aside { display: none; }
  .show { position: absolute; top: 10px; left: 10px; z-index: 5; background: var(--bg); }
  .start { display: grid; place-items: center; height: 100dvh; }
  .failed { padding: 20vh 20px; text-align: center; }
  @media (max-width: 760px) {
    .app { grid-template: 1fr auto / 1fr; }
    .wide aside { display: block; }
    .show { display: none; }
    aside { position: fixed; inset: 0 auto 0 0; width: min(300px, 86vw); z-index: 20; padding-bottom: env(safe-area-inset-bottom); transform: translateX(-102%); visibility: hidden; transition: transform 0.18s, visibility 0.18s; }
    aside.open { transform: none; visibility: visible; box-shadow: var(--shadow); }
    .backdrop { position: fixed; inset: 0; z-index: 10; background: var(--backdrop); }
  }
</style>
