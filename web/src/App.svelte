<script lang="ts">
  import { go, onLinkClick, openTask, route } from './lib/router.svelte'
  import { inbox, openTasks, project, store } from './lib/store.svelte'
  import { start } from './lib/sync.svelte'
  import { toast } from './lib/toasts.svelte'
  import CompletedList from './ui/CompletedList.svelte'
  import ConnectionStatus from './ui/ConnectionStatus.svelte'
  import Help from './ui/Help.svelte'
  import Icon from './ui/Icon.svelte'
  import Modal, { dialogs } from './ui/Modal.svelte'
  import Search from './ui/Search.svelte'
  import Sidebar from './ui/Sidebar.svelte'
  import TaskDetail from './ui/TaskDetail.svelte'
  import TaskEditor, { type Defaults } from './ui/TaskEditor.svelte'
  import Toasts from './ui/Toasts.svelte'
  import AcceptInvite from './views/AcceptInvite.svelte'
  import Admin from './views/Admin.svelte'
  import ProjectView from './views/ProjectView.svelte'
  import Settings from './views/Settings.svelte'
  import TaskQuery from './views/TaskQuery.svelte'
  import Today from './views/Today.svelte'
  import Upcoming from './views/Upcoming.svelte'
  import Welcome from './views/Welcome.svelte'

  let failed = $state('')
  start()
    .then(() => {
      // Connecting an account from the settings failed.
      const error = new URLSearchParams(location.search).get('sso_error')
      if (store.user && error) {
        toast(error, { error: true })
        go('/settings', true)
      }
    })
    .catch((error: Error) => (failed = error.message))

  let overlay = $state<'add' | 'search' | 'help' | null>(null)
  let menuOpen = $state(false)

  const page = $derived(route.path.split('/')[1])
  const param = $derived(decodeURIComponent(route.path.split('/')[2] ?? ''))
  const task = $derived(route.task ? store.tasks.find(({ id }) => id === route.task) : undefined)
  const current = $derived(page === 'project' ? project(param) : undefined)

  $effect(() => {
    void route.path
    menuOpen = false
  })
  // The open task was completed, deleted or is no longer shared.
  $effect(() => {
    if (store.user && route.task && !task) openTask(null)
  })
  $effect(() => {
    document.title = current ? `${current.name} · Wobbo` : 'Wobbo'
  })

  // Quick add starts from what is on screen.
  const defaults = $derived.by<Defaults>(() => {
    if (page === 'project' && current) return { project_id: current.id }
    if (page === '' || page === 'today') return { due_date: store.today }
    if (page === 'label') return { labels: [param] }
    return {}
  })

  let chord = 0
  function onkeydown(event: KeyboardEvent) {
    if (!store.user || event.defaultPrevented) return
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault()
      if (!document.querySelector('dialog[open]')) overlay = 'search'
      return
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return
    if ((event.target as Element).closest('input, textarea, select, dialog, [popover]')) return
    const afterG = Date.now() - chord < 1000
    chord = 0
    const actions: Record<string, () => void> = afterG
      ? { i: () => go('/inbox'), t: () => go('/today'), u: () => go('/upcoming') }
      : {
          q: () => (overlay = 'add'),
          '/': () => (overlay = 'search'),
          '?': () => (overlay = 'help'),
          g: () => (chord = Date.now()),
        }
    if (actions[event.key]) {
      event.preventDefault()
      actions[event.key]()
    }
  }
  const close = () => (overlay = null)
</script>

<svelte:window {onkeydown} />
<svelte:document onclick={onLinkClick} />

{#if failed}
  <p class="failed">{failed}. <button type="button" class="link" onclick={() => location.reload()}>Try again</button></p>
{:else if store.ready && !store.user && store.auth}
  <Welcome />
{:else if store.ready && store.user}
  <div class="app">
    <aside class={{ open: menuOpen }}>
      <Sidebar onadd={() => { menuOpen = false; overlay = 'add' }} onsearch={() => { menuOpen = false; overlay = 'search' }} onhelp={() => (overlay = 'help')} />
    </aside>
    {#if menuOpen}<button type="button" class="backdrop" aria-label="Close menu" onclick={() => (menuOpen = false)}></button>{/if}
    <main>
      <button type="button" class="icon-btn hamburger" aria-label="Open menu" onclick={() => (menuOpen = true)}><Icon name="menu" size={22} /></button>
      <ConnectionStatus />
      {#if page === '' || page === 'today'}
        <Today />
      {:else if page === 'inbox'}
        <ProjectView project={inbox()} />
      {:else if page === 'upcoming'}
        <Upcoming />
      {:else if current}
        {#key current.id}<ProjectView project={current} />{/key}
      {:else if page === 'label'}
        <TaskQuery title="@{param}" tasks={openTasks().filter((task) => task.labels.includes(param))} defaults={{ labels: [param] }} empty="No tasks have this label." />
      {:else if page === 'assigned'}
        <TaskQuery title="Assigned to me" tasks={openTasks().filter((task) => task.assignee_id === store.user?.id)} empty="Tasks that others assign to you in shared projects show up here." />
      {:else if page === 'completed'}
        <div class="page"><header><h1>Completed</h1></header><CompletedList /></div>
      {:else if page === 'settings'}
        <Settings />
      {:else if page === 'admin' && store.user.is_admin}
        <Admin />
      {:else if page === 'invite'}
        <AcceptInvite token={param} />
      {:else}
        <div class="page"><header><h1>Not found</h1></header><p>This page doesn't exist, or you have no access to it. <a href="/today">Go to today</a></p></div>
      {/if}
    </main>
    <button type="button" class="fab" aria-label="Add task" onclick={() => (overlay = 'add')}><Icon name="plus" size={26} /></button>
  </div>

  {#if task}{#key task.id}<TaskDetail {task} />{/key}{/if}
  {#if overlay === 'add'}
    <Modal title="Add task" bare width={560} onclose={close}><TaskEditor {defaults} onclose={close} /></Modal>
  {:else if overlay === 'search'}
    <Search onclose={close} />
  {:else if overlay === 'help'}
    <Help onclose={close} />
  {/if}
{/if}
{#if !dialogs.length}<Toasts />{/if}

<style>
  .app { display: grid; grid-template-columns: 272px 1fr; height: 100dvh; }
  aside { background: var(--bg-side); overflow-y: auto; }
  main { overflow-y: auto; min-width: 0; position: relative; }
  .hamburger, .fab { display: none; }
  .failed { padding: 20vh 20px; text-align: center; }
  @media (max-width: 760px) {
    .app { grid-template-columns: 1fr; }
    aside { position: fixed; inset: 0 auto 0 0; width: min(300px, 86vw); z-index: 20; transform: translateX(-102%); visibility: hidden; transition: transform 0.18s, visibility 0.18s; }
    aside.open { transform: none; visibility: visible; box-shadow: var(--shadow); }
    .backdrop { position: fixed; inset: 0; z-index: 10; background: rgb(10 20 16 / 0.4); }
    .hamburger { display: grid; position: absolute; top: 12px; left: 10px; width: 36px; height: 36px; }
    .fab { display: grid; place-items: center; position: fixed; right: 18px; bottom: 18px; width: 54px; height: 54px; border-radius: 17px; background: var(--accent); color: var(--on-accent); box-shadow: var(--shadow); }
  }
</style>
