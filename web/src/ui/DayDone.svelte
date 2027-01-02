<script lang="ts">
  // What was completed today, and what is next once nothing is left.
  import { countsWaiting } from '../lib/completed.svelte'
  import { nameOf } from '../lib/prose'
  import { formatDate, localDate } from '../lib/dates'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import { connection, load } from '../lib/sync.svelte'
  import type { Task } from '../lib/types'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'

  let { finished, next }: { finished: boolean; /** What comes up first after today. */ next: Task[] } = $props()

  let completed = $state.raw<{ at: number }[]>([])
  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    void connection.loads
    // It's only a nice extra, so leave it out when this fails.
    load<{ recent: { at: number }[] }>('/stats?days=2').then((stats) => (completed = stats?.recent ?? [])).catch(() => {})
  })
  const counted = countsWaiting(() => completed)
  const done = $derived(counted.all.filter(({ at }) => localDate(at) === store.today).length)
  const { goal } = $derived(settings())
  const count = $derived(goal && done < goal ? `${done} of ${goal}` : `${done}`)
</script>

{#if finished}
  <Empty mood={done ? 'happy' : 'calm'} title="You’re done for today" text={done ? `You completed ${done} ${done === 1 ? 'task' : 'tasks'}. Enjoy the rest of your day.` : 'Enjoy the rest of your day, or get ahead with something from Upcoming.'} />
  {#if next.length}
    <a class="next small muted" href="/upcoming">
      <span>{formatDate(next[0].due_date!, store.today)}</span>
      <strong class="truncate">{nameOf(next[0])}</strong>
      {#if next.length > 1}<span>and {next.length - 1} more</span>{/if}
    </a>
  {/if}
{:else if done}
  <a class="done small muted" href="/completed"><Icon name="check" size={15} />{count} completed today</a>
{/if}

<style>
  a { width: fit-content; max-width: 100%; border-radius: 8px; }
  a:hover { color: var(--text); background: var(--bg-hover); }
  .done { display: flex; align-items: center; gap: 7px; margin-top: 10px; padding: 5px 9px 5px 3px; }
  .done > :global(svg) { color: var(--accent); }
  .next { display: flex; gap: 7px; margin: -40px auto 0; padding: 8px 14px; border: 1px solid var(--line); border-radius: 12px; }
  .next span { flex: none; }
  .next strong { min-width: 0; font-weight: 600; color: var(--text); }
</style>
