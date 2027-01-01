<script lang="ts">
  // Navigation within reach of a thumb, on phones.
  import { route } from '../lib/router.svelte'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    menuOpen: boolean
    onmenu: () => void
    onadd: () => void
    onsearch: () => void
  }
  const path = $derived(route.path === '/' ? `/${settings().home}` : route.path)
  let { menuOpen, onmenu, onadd, onsearch }: Props = $props()
</script>

<nav aria-label="Shortcuts" inert={menuOpen}>
  <a href="/today" class={{ active: path === '/today' }} aria-current={path === '/today' ? 'page' : undefined}><Icon name="today" size={22} />Today</a>
  <a href="/upcoming" class={{ active: path === '/upcoming' }} aria-current={path === '/upcoming' ? 'page' : undefined}><Icon name="upcoming" size={22} />Upcoming</a>
  <button type="button" class="add" aria-label="Add task" onclick={onadd}><Icon name="plus" size={26} /></button>
  <button type="button" onclick={onsearch}><Icon name="search" size={22} />Search</button>
  <button type="button" data-menu aria-label={store.unread?.length ? 'Browse, open menu, with unread notifications' : 'Browse, open menu'} aria-expanded={menuOpen} onclick={onmenu}><span class="icon"><Icon name="menu" size={22} />{#if store.unread?.length}<span class="new"></span>{/if}</span>Browse</button>
</nav>

<style>
  nav { display: none; }
  @media (max-width: 760px) {
    nav { user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; display: grid; grid-template-columns: repeat(5, 1fr); align-items: center; padding: 5px 6px calc(5px + env(safe-area-inset-bottom)); background: var(--bg); border-top: 1px solid var(--line); }
    a, button { display: grid; justify-items: center; gap: 2px; min-height: 44px; align-content: center; border-radius: 10px; touch-action: manipulation; -webkit-tap-highlight-color: transparent; color: var(--muted); font-size: 11.5px; }
    .icon { position: relative; display: grid; }
    .new { position: absolute; top: -2px; right: -5px; width: 9px; height: 9px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 2px var(--bg); }
    .active { color: var(--accent); font-weight: 650; }
    :is(a, button):active { background: var(--bg-hover); }
    .add { place-items: center; place-self: center; width: 50px; height: 42px; border-radius: 14px; background: var(--accent); color: var(--on-accent); }
  }
</style>
