<script lang="ts">
  import { dropUnfinished, findUnfinished, onUnfinished, storeUnfinished } from './lib/unfinished'
  import { takeSsoError } from './lib/sso'
  import { tick, untrack } from 'svelte'
  import { go, onLinkClick, openTask, returning, route } from './lib/router.svelte'
  import { inbox, openTasks, project, remembered, serverName, store, waitingTasks } from './lib/store.svelte'
  import { tintOf } from './lib/looks'
  import { keepImages, lookOf } from './lib/looks.svelte'
  import { isLost, toContent } from './lib/focus'
  import { onDialogKey, onTaskKey } from './lib/keys'
  import { applySettings, settings, shareTimezone, uses } from './lib/settings.svelte'
  import { hint, isOff } from './lib/shortcuts.svelte'
  import { openByItself, openedFor } from './lib/app-link.svelte'
  import { startReminders } from './lib/reminders.svelte'
  import { confirmDeleteLabel, gone } from './lib/actions'
  import { clearSelection, isChoosing, selectAll, selectedCompleted, selectedTasks } from './lib/selection.svelte'
  import { change, connection, start } from './lib/sync.svelte'
  import { colorStatusBar, swipes, type Swipe } from './lib/touch'
  import { ADMIN_TABS, TABS } from './lib/tabs'
  import { templateDialog } from './lib/template-actions.svelte'
  import { nameOf } from './lib/prose'
  import { announce, toast, undoLast } from './lib/toasts.svelte'
  import AppBar from './ui/AppBar.svelte'
  import AskDialog from './ui/AskDialog.svelte'
  import CompletedTask from './ui/CompletedTask.svelte'
  import CompletedList from './ui/CompletedList.svelte'
  import ConnectionStatus from './ui/ConnectionStatus.svelte'
  import Empty from './ui/Empty.svelte'
  import Icon from './ui/Icon.svelte'
  import Lazy from './ui/Lazy.svelte'
  import LabelDialog from './ui/LabelDialog.svelte'
  import TabBar from './ui/TabBar.svelte'
  import Modal, { dialogs } from './ui/Modal.svelte'
  import ProjectDialog from './ui/ProjectDialog.svelte'
  import Search from './ui/Search.svelte'
  import SelectionBar from './ui/SelectionBar.svelte'
  import { panel as noticesPanel } from './ui/Notices.svelte'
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
  const ConnectApp = () => import('./views/ConnectApp.svelte')
  const Admin = () => import('./views/Admin.svelte')
  const Help = () => import('./ui/Help.svelte')
  const Plan = () => import('./views/Plan.svelte')
  const Settings = () => import('./views/Settings.svelte')
  const Setup = () => import('./views/Setup.svelte')
  const Statistics = () => import('./views/Statistics.svelte')
  const TemplateDialogs = () => import('./ui/TemplateDialogs.svelte')
  const Trash = () => import('./views/Trash.svelte')

  startReminders()

  let failed = $state('')
  const begin = () => start()
    .then(() => {
      failed = ''
      // Connecting an account from the settings failed.
      const error = store.user ? takeSsoError() : ''
      if (store.user && error) {
        toast(error, { error: true })
        go('/settings/account', true)
      }
    })
    .catch((error: Error) => (failed = error.message))
  begin()
  // Continues by itself, like the rest of the app does.
  $effect(() => {
    if (!failed) return
    const timer = setInterval(begin, 5000)
    return () => clearInterval(timer)
  })

  let overlay = $state<'add' | 'search' | 'help' | 'project' | null>(null)
  /** What was typed in the search, to add as a task. */
  let draft = $state.raw<Defaults>({})
  /** The project that a task is being added to. */
  let addingToId = $state('')
  const addingTo = $derived(project(addingToId))
  let menuOpen = $state(false)
  let editingLabel = $state(false)
  // Whoever opens a task knows about it.
  $effect(() => {
    const id = route.task
    if (!id || !store.unread?.includes(id)) return
    untrack(() => change('POST', '/notices/read', { task_id: id }, () => (store.unread = store.unread?.filter((subject) => subject !== id))))
  })

  const sidebar = remembered<'shown' | 'hidden'>('sidebar', 'shown')
  async function toggleSidebar() {
    sidebar.value = sidebar.value === 'shown' ? 'hidden' : 'shown'
    await tick()
    // The button is in another place now.
    if (isLost() || document.activeElement?.checkVisibility?.() === false) [...document.querySelectorAll<HTMLElement>('[aria-label="Hide sidebar"], [aria-label^="Show sidebar"]')].find((button) => button.offsetParent)?.focus()
  }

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

  // The color of a project goes all the way to the top of the screen.
  $effect(() => {
    void look
    if (store.ready) colorStatusBar()
  })

  // From a shortcut of the installed app, or shared from another one.
  $effect(() => {
    if (!store.user || (page !== 'add' && page !== 'search')) return
    const shared = new URLSearchParams(location.search)
    const parts = ['title', 'text', 'url'].map((name) => shared.get(name)?.replace(/\s+/g, ' ').trim() ?? '')
    // Some repeat the address or the title in the text.
    const text = parts.filter((part, i) => part && !parts.some((other, j) => j !== i && other.includes(part) && (other !== part || j < i))).join(' ')
    const next = page === 'add' ? 'add' : 'search'
    untrack(() => {
      go('/', true)
      draft = next === 'add' ? { text } : {}
      overlay = next
    })
  })

  // Before anything shows a time.
  $effect.pre(applySettings)
  // Once per visit, or two open devices could keep correcting each other.
  const signedIn = $derived(!!store.user)
  $effect(() => {
    if (!signedIn) return void (menuOpen = false)
    sessionStorage.removeItem('signed-out')
    const { id, email } = untrack(() => store.user!)
    if (openedFor && openedFor !== id) toast(`This browser is signed in as ${email}, which isn’t the account in the app. Sign out here to use that one.`, { seconds: 20 })
    untrack(shareTimezone)
    untrack(openByItself)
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
  /** What it was called, unless it was completed here. */
  let openName = ''
  let elsewhere = $state<string>()
  $effect(() => {
    if (task) {
      // What we have may be outdated until then.
      if (connection.loaded) shown = task.id
      openName = task.completed_at ? '' : nameOf(task)
      elsewhere = undefined
    } else if (!store.user || !route.task) {
      // Someone may open it again from the completed ones.
      elsewhere = shown = undefined
    } else if (shown === route.task) {
      if (openName && !gone.has(route.task)) toast(`“${openName}” isn’t here anymore. It was completed, deleted or moved.`)
      untrack(() => openTask(null))
    } else if (connection.loaded || !connection.online) {
      elsewhere = route.task
    }
  })
  $effect(() => {
    const names: Record<string, string> = {
      today: 'Today', inbox: 'Inbox', invite: 'Invite', upcoming: 'Upcoming', assigned: 'Assigned to me', waiting: 'Waiting', completed: 'Completed', trash: 'Trash', activity: 'Activity', statistics: 'Statistics', plan: 'Plan my day', settings: 'Settings', admin: 'Administration', setup: 'Set up your server', 'connect-app': 'Sign in to the app', label: `@${param}`,
    }
    const tab = param && [...TABS, ...ADMIN_TABS].find(({ path }) => path === `/${page}/${param}`)
    const name = !store.user ? undefined : tab ? `${tab.title} · ${names[page]}` : (current?.name ?? names[page] ?? 'Not found')
    document.title = name ? `${name} · ${serverName()}` : serverName()
  })

  // Browsers tell that another page opened, and start at the top of it. That doesn't
  // happen by itself here.
  let before: string | undefined
  /** How far each page was scrolled, for going back to it. */
  const scrolled = new Map<string, number>()
  $effect.pre(() => {
    void route.path
    const main = document.getElementById('content')
    if (main && before) scrolled.set(before, main.scrollTop)
  })
  $effect(() => {
    const { path } = route
    if (!store.user) {
      // Signing in opens a page too.
      if (store.ready) before = ''
      return
    }
    if (before !== undefined && before !== path) {
      const main = document.getElementById('content')
      if (main) main.scrollTop = returning.value ? (scrolled.get(path) ?? 0) : 0
      tick().then(() => {
        announce(document.title.split(' · ')[0])
        // What was clicked on is gone, or behind the closed menu.
        const covered = !!document.activeElement?.closest('aside') && matchMedia('(max-width: 760px)').matches
        if (isLost() || covered) toContent()
      })
    }
    before = path
  })

  // Quick add starts from what is on screen.
  const defaults = $derived.by<Defaults>(() => {
    if (page === 'project' && current) return { project_id: current.id }
    if (page === 'today' || page === 'plan') return { due_date: store.today }
    if (page === 'label') return { labels: [param] }
    return {}
  })

  async function closeMenu() {
    menuOpen = false
    // Until then it can't get the focus.
    await tick()
    document.querySelector<HTMLElement>('nav [data-menu]')?.focus()
  }

  // It's only a menu on a narrow screen.
  const narrow = matchMedia('(max-width: 760px)')
  $effect(() => {
    const widen = () => { if (!narrow.matches) menuOpen = false }
    narrow.addEventListener('change', widen)
    return () => narrow.removeEventListener('change', widen)
  })
  /** While the menu is swiped away. */
  let menuSwipe = $state.raw<Swipe | null>(null)
  // On Android, the back button closes it. Others go back a page, see lib/router.svelte.ts.
  $effect(() => {
    const Watcher = (window as { CloseWatcher?: new () => EventTarget & { destroy: () => void } }).CloseWatcher
    if (!menuOpen || !Watcher) return
    const watcher = new Watcher()
    watcher.addEventListener('close', closeMenu)
    return () => watcher.destroy()
  })

  /** The bell is in the sidebar, so that has to be there. */
  async function openNotices() {
    if (narrow.matches) menuOpen = true
    else sidebar.value = 'shown'
    // The search has to be gone, as nothing else can get the focus until then.
    await tick()
    noticesPanel.open = true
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
    const typing = !!document.querySelector('dialog[open]') || !!(event.target as Element).closest('input, textarea, select, dialog, [popover]:not([role=status])')
    if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'z' && !typing) {
      if (undoLast()) event.preventDefault()
      return
    }
    if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'a' && !typing) {
      if (!selectedTasks().length && !selectedCompleted().length && !isChoosing()) return
      event.preventDefault()
      void selectAll().then((count) => announce(`${count} selected`))
      return
    }
    if (event.ctrlKey || event.metaKey) return
    if (event.altKey && !event.key.startsWith('Arrow')) return
    if (typing) return onDialogKey(event)
    if (isOff(event)) return
    const afterG = Date.now() - chord < 1000
    chord = 0
    const actions: Record<string, () => void> = afterG
      ? { i: () => go('/inbox'), t: () => go('/today'), u: () => go('/upcoming'), ...(uses('plan') && { p: () => go('/plan') }), n: openNotices, s: () => go('/settings') }
      : {
          q: () => (overlay = 'add'),
          '/': () => (overlay = 'search'),
          '?': () => (overlay = 'help'),
          m: toggleSidebar,
          z: undoLast,
          g: () => (chord = Date.now()),
        }
    if (!afterG && onTaskKey(event)) return
    if (actions[event.key]) {
      event.preventDefault()
      actions[event.key]()
    }
  }
  /** Closing takes a moment. Something else may have opened meanwhile, so leave that alone. */
  const closes = (which: typeof overlay) => () => {
    if (overlay !== which) return
    overlay = null
    draft = {}
  }
  /** What someone was typing when the session ended. */
  let interrupted: { user?: string; draft: Defaults } | undefined
  let latest: string | undefined
  $effect(() => {
    const id = store.user?.id
    if (!id) return
    latest = id
    if (!interrupted) {
      const stored = findUnfinished(id)
      if (stored) untrack(() => onunfinished(stored))
      return
    }
    const { user } = interrupted
    dropUnfinished()
    draft = user === id ? interrupted.draft : {}
    interrupted = undefined
    overlay = user === id ? 'add' : null
  })
  // Afterwards, as the one who signed out still is there while what they typed in goes away.
  const onunfinished = (unfinished: Defaults) => queueMicrotask(() => {
    if (store.user) offer(unfinished)
    else interrupted = { user: latest, draft: unfinished }
    // For when the page is loaded again before it's continued. Signing in can go by another website.
    if (latest) storeUnfinished(latest, unfinished)
  })
  function offer(unfinished: Defaults) {
    toast('That task wasn’t added', { action: { label: 'Continue', run: () => { draft = unfinished; overlay = 'add' } }, seconds: 20, ongone: dropUnfinished })
  }
  onUnfinished(onunfinished)
  // It's about something of who signed out.
  $effect(() => { if (!store.user) templateDialog.open = null })
</script>

<svelte:window {onkeydown} />
<svelte:document onclick={onLinkClick} />

{#if failed}
  <main class="failed">
    <Empty icon="offline" title={failed} text="Check your connection, or whether the server is running. This page continues by itself." />
    <button type="button" class="btn" onclick={() => location.reload()}>Try again</button>
  </main>
{:else if store.ready && (page === 'reset' || page === 'confirm') && param}
  <Welcome />
{:else if store.ready && !store.user && store.auth}
  <Welcome />
{:else if store.ready && store.user}
  <a href="#content" class="skip btn primary" onclick={(event) => { event.preventDefault(); toContent() }}>Skip to content</a>
  <div class={['app', { wide: sidebar.value === 'hidden' }]}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <!-- Also when a link is for the page that is open already. -->
    <aside class={{ open: menuOpen }} onclick={(event) => {
      const link = (event.target as Element).closest('a')
      if (link && menuOpen) link.pathname === route.path ? void closeMenu() : (menuOpen = false)
    }} style:translate={menuSwipe && menuSwipe.x < 0 ? `${menuSwipe.x}px` : undefined} {@attach swipes(() => menuOpen, (next) => (menuSwipe = next), (right) => right || closeMenu())} {@attach (element) => { if (menuOpen) element.querySelector<HTMLElement>('a.active, a')?.focus() }}>
      <Sidebar onadd={(given) => { menuOpen = false; if (given) draft = { due_date: undefined, project_id: undefined, labels: undefined, ...given } as Defaults; overlay = 'add' }} onsearch={() => { menuOpen = false; overlay = 'search' }} onhelp={() => (overlay = 'help')} onhide={toggleSidebar} onleave={() => (menuOpen = false)} />
    </aside>
    {#if menuOpen}<button type="button" class="backdrop" aria-label="Close menu" onclick={closeMenu}></button>{/if}
    <main id="content" inert={menuOpen} {...tintOf(look)}>
      {#if sidebar.value === 'hidden'}
        <button type="button" class="icon-btn show" aria-label={store.unread?.length ? 'Show sidebar, with unread notifications' : 'Show sidebar'} title={hint('Show sidebar', 'm')} onclick={toggleSidebar}><Icon name="sidebar" />{#if store.unread?.length}<span class="new"></span>{/if}</button>
      {/if}
      <AppBar />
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
            <button type="button" class="icon-btn" title="Delete label" aria-label="Delete label" onclick={async () => { const path = route.path; if ((await confirmDeleteLabel(param)) && route.path === path) go('/', true) }}><Icon name="trash" /></button>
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
      {:else if page === 'setup' && store.user.is_admin}
        <Lazy load={Setup} />
      {:else if page === 'connect-app'}
        <Lazy load={ConnectApp} />
      {:else if page === 'invite'}
        <Lazy load={AcceptInvite} token={param} />
      {:else}
        <div class="page">
          <header><h1>Not found</h1></header>
          {#if page === 'project'}<Empty mood="puzzled" title="This project isn’t here" text="It may have been deleted, or is no longer shared with you." />
          {:else}<Empty mood="puzzled" title="This page doesn’t exist" text="Or it is only there for administrators." />{/if}
          <a class="btn away" href="/today">Go to today</a>
        </div>
      {/if}
      <SelectionBar />
    </main>
    <TabBar {menuOpen} onmenu={() => (menuOpen = !menuOpen)} onadd={() => (overlay = 'add')} onsearch={() => (overlay = 'search')} />
  </div>

  {#if task}{#key task.id}<TaskDetail {task} />{/key}{/if}
  {#if elsewhere}{#key elsewhere}<CompletedTask id={elsewhere} />{/key}{/if}
  {#if templateDialog.open}<Lazy load={TemplateDialogs} dialog onclose={() => (templateDialog.open = null)} />{/if}
  {#if overlay === 'add'}
    <Modal title="Add task" look={addingTo && lookOf(addingTo)} bare width={560} onclose={closes('add')}>{#key draft}<TaskEditor onplace={(id) => (addingToId = id)} defaults={{ ...defaults, ...draft }} onclose={closes('add')} {onunfinished} plain />{/key}</Modal>
  {:else if overlay === 'search'}
    <Search onclose={closes('search')} onadd={(text) => { draft = { text }; overlay = 'add' }} onhelp={() => (overlay = 'help')} onproject={() => (overlay = 'project')} onnotices={openNotices} />
  {:else if overlay === 'project'}
    <ProjectDialog onclose={closes('project')} />
  {:else if overlay === 'help'}
    <Lazy load={Help} dialog onclose={closes('help')} />
  {/if}
  <!-- Last, as it goes on top of the others. -->
  <AskDialog />
{:else if !store.ready}
  <div class="start"><Loading /></div>
{/if}
{#if store.user && connection.closed && !store.user.is_admin}<Maintenance />{/if}
{#if !dialogs.length}<Toasts selecting={selectedTasks().length > 0 || selectedCompleted().length > 0 || isChoosing()} />{/if}

<style>
  .app { display: grid; grid-template-columns: var(--sidebar, 272px) 1fr; height: 100dvh; }
  aside { background: var(--bg-side); overflow-y: auto; }
  /* The bar for what is selected covers the last ones. */
  main:has(> :global([role='toolbar'])) { scroll-padding-bottom: 90px; }
  @media (max-width: 760px) { main:has(> :global([role='toolbar'])) { scroll-padding-bottom: 140px; } }
  main { background: var(--bg); overflow-y: auto; min-width: 0; position: relative; }
  .skip { position: fixed; top: 8px; left: 8px; z-index: 30; }
  .skip:not(:focus) { translate: 0 -200%; }
  /* Keeps clear of the camera, when a phone is held sideways. */
  .app { padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left); }
  /* Dialogs are in the middle of what is next to the sidebar, see Modal.svelte. */
  :global(:root:has(.app:not(.wide))) { --sidebar: 272px; }
  .wide { grid-template-columns: 1fr; }
  .wide aside { display: none; }
  .show { position: absolute; top: 10px; left: 10px; z-index: 5; background: var(--bg); }
  .show .new { position: absolute; top: 4px; right: 4px; width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  .start { display: grid; place-items: center; height: 100dvh; }
  .failed { display: grid; place-content: center; justify-items: center; height: 100dvh; }
  .failed .btn { margin-top: -40px; }
  .away { display: block; width: fit-content; margin: -44px auto 0; }
  @media (max-width: 760px) {
    :global(:root:has(.app)) { --sidebar: 0px !important; }
    .app { grid-template: 1fr auto / 1fr; }
    .wide aside { display: block; }
    .show { display: none; }
    aside { position: fixed; inset: 0 auto 0 0; width: min(300px, 86vw); z-index: 20; padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom) env(safe-area-inset-left); touch-action: pan-y; overscroll-behavior: contain; transform: translateX(-102%); visibility: hidden; transition: transform 0.18s, visibility 0.18s; }
    aside.open { transform: none; visibility: visible; box-shadow: var(--shadow); }
    .backdrop { position: fixed; inset: 0; z-index: 10; background: var(--backdrop); animation: fade 0.18s; }
  }
</style>
