<script lang="ts">
  import { ADMIN_TABS, showTab } from '../lib/tabs'
  import AdminLog from '../ui/admin/Log.svelte'
  import Maintenance from '../ui/admin/Maintenance.svelte'
  import Options from '../ui/admin/Options.svelte'
  import Overview from '../ui/admin/Overview.svelte'
  import People from '../ui/admin/People.svelte'

  let { tab }: { tab: string } = $props()
  const current = $derived(`/admin${tab && `/${tab}`}`)
  const pages: Record<string, typeof Overview> = { '': Overview, people: People, settings: Options, maintenance: Maintenance, log: AdminLog }
  const Page = $derived(pages[tab])
</script>

<div class="page">
  <header><h1>Administration</h1></header>
  <nav class="tabs" aria-label="Administration">
    {#each ADMIN_TABS as { path, title } (path)}
      <a href={path} aria-current={path === current ? 'page' : undefined} {@attach showTab(path === current)}>{title === 'People and invites' ? 'People' : title === 'Server settings' ? 'Settings' : title}</a>
    {/each}
  </nav>
  {#if Page}<Page />{:else}<p>This page doesn't exist. <a href="/admin">Go to the overview</a></p>{/if}
</div>

<style>
  .page { max-width: 900px; }
</style>
