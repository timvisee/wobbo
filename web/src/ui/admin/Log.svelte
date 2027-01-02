<script lang="ts">
  // What happened that matters for security, a page at a time.
  import { ask } from '../../lib/admin'
  import { formatMoment } from '../../lib/dates'
  import Empty from '../Empty.svelte'
  import Icon from '../Icon.svelte'
  import PersonPicker from './PersonPicker.svelte'
  import { log } from './shared.svelte'
  import Loading from '../Loading.svelte'

  interface Entry { id: string; at: number; area: string; user_id: string | null; user_name: string; user_email: string; ip: string; action: string }
  interface Page { entries: Entry[]; next: string | null }
  const AREAS: Record<string, string> = { 'sign-in': 'Signing in', accounts: 'Accounts', sharing: 'Sharing', apps: 'Apps and links', data: 'Data', server: 'Server' }

  let area = $state('')
  let text = $state('')
  /** What to search for, once typing stops. */
  let words = $state('')
  let page = $state.raw<Page>()
  let busy = $state(false)
  let failed = $state(false)
  const query = $derived(`${new URLSearchParams({ area, q: words, user: log.person?.id ?? '' })}`)

  $effect(() => {
    const wanted = text.trim()
    const timer = setTimeout(() => (words = wanted), 250)
    return () => clearTimeout(timer)
  })
  function load() {
    const wanted = query
    return ask<Page>('GET', `/admin/log?${wanted}`).then((result) => { if (wanted !== query) return
      page = result ?? page
      failed = !page
    })
  }
  $effect(() => void load())
  async function more() {
    const wanted = query
    busy = true
    const older = await ask<Page>('GET', `/admin/log?${wanted}&before=${page!.next}`)
    if (older && wanted === query) page = { entries: [...page!.entries, ...older.entries], next: older.next }
    busy = false
  }
  const isBad = ({ action }: Entry) => /^(Failed|Refused)/.test(action)
</script>

<p class="muted small">Who signed in, who got access to what, and what administrators did. It never says what is in tasks or what projects are called.</p>
<div class="row filters">
  <input class="field grow" type="search" placeholder="Search, also for an address" aria-label="Search the log" bind:value={text} />
  <select class="field" aria-label="What happened" bind:value={area}>
    <option value="">Everything</option>
    {#each Object.entries(AREAS) as [value, name] (value)}<option {value}>{name}</option>{/each}
  </select>
  <PersonPicker label="Who" bind:value={log.person} />
  <a class="btn" href="/api/admin/log.csv?{query}" download="wobbo-log.csv"><Icon name="download" size={16} />Download</a>
</div>
{#if page?.entries.length}
  <div class="log"><table>
    <thead><tr><th>When</th><th>Who</th><th>What</th><th>From</th></tr></thead>
    <tbody>
      {#each page.entries as entry (entry.id)}
        <tr>
          <td class="muted when">{formatMoment(entry.at)}</td>
          <td>{entry.user_name || 'Unknown'}{#if entry.user_email}<br /><span class="small muted">{entry.user_email}</span>{/if}</td>
          <td class={{ bad: isBad(entry) }}>{entry.action}</td>
          <td class="muted small">{entry.ip}</td>
        </tr>
      {/each}
    </tbody>
  </table></div>
  {#if page.next}<button type="button" class="btn more" aria-busy={busy} disabled={busy} onclick={more}>Show older</button>{/if}
{:else if page}
  <Empty icon="shield" title={area || words || log.person ? 'Nothing found' : 'Nothing happened yet'} text="Signing in, sharing, access for apps and changes by administrators show up here." />
{:else}<Loading {failed} retry={load} />{/if}

<style>
  .filters { flex-wrap: wrap; margin: 14px 0 6px; }
  .filters .grow { min-width: 190px; }
  .filters select { width: auto; }
  @media (max-width: 760px) { .filters .grow { flex-basis: 100%; } .filters select, .filters :global(.picker-btn) { flex: 1; max-width: none; font-size: 16px; } }
  table { width: 100%; border-collapse: collapse; font-size: 14.5px; line-height: 1.4; }
  th { text-align: left; font-size: 13px; color: var(--muted); }
  th, td { padding: 8px 18px 8px 0; border-bottom: 1px solid var(--line-soft); vertical-align: top; overflow-wrap: anywhere; }
  .log { container-type: inline-size; }
  .when { white-space: nowrap; }
  .bad { color: var(--danger); }
  .more { margin: 16px auto 0; }
  @container (max-width: 820px) {
    thead { display: none; }
    tr { display: grid; grid-template-columns: 1fr auto; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
    td { padding: 0; border: 0; }
    td:nth-child(3) { order: -2; grid-column: 1 / -1; font-weight: 500; }
    td:nth-child(2) { order: -1; }
    td:nth-child(4) { grid-column: 1 / -1; }
  }
</style>
