<script lang="ts">
  import { untrack } from 'svelte'
  import { formatPastDay, localDate } from '../lib/dates'
  import { deleteTasks } from '../lib/actions'
  import { CompletedTasks } from '../lib/completed.svelte'
  import { askFirst } from '../lib/question.svelte'
  import { route } from '../lib/router.svelte'
  import { clearSelection, isChoosing, startChoosing } from '../lib/selection.svelte'
  import { store } from '../lib/store.svelte'
  import CompletedRows from './CompletedRows.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  let { projectId }: { projectId?: string } = $props()

  let search = $state('')
  // Continues from the search of everything.
  let taken: string | undefined
  $effect(() => {
    // Not again when a task closes, as someone may look for something else by then.
    if (!route.find || projectId || route.find === taken) return
    search = taken = route.find
  })
  // Those that aren't on screen anymore can't stay selected.
  $effect(() => {
    void search
    untrack(clearSelection)
  })
  const completed = new CompletedTasks(() => ({ projectId, search }))
  const tasks = $derived(completed.tasks)
  const groups = $derived(Object.entries(Object.groupBy(tasks ?? [], (task) => localDate(task.completed_at!))))

  /** To delete at once. */
  const MOST = 1000
  async function removeAll() {
    // Also those that aren't on screen yet.
    const all = completed.hasMore ? await completed.all(MOST) : $state.snapshot(tasks!)
    if (!all?.length) return
    const what = all.length === 1 ? 'this completed task' : `${all.length >= MOST ? 'the last ' : ''}${all.length.toLocaleString()} completed tasks`
    const yes = await askFirst({ title: `Delete ${what}?`, text: `You can restore ${all.length === 1 ? 'it' : 'them'} from the trash for a while. Your statistics stay the same.`, button: all.length === 1 ? 'Delete task' : 'Delete tasks', danger: true })
    if (yes) deleteTasks(all)
  }
</script>

<div class="top">
  <input class="field" type="search" placeholder="Find a completed task" aria-label="Find a completed task" bind:value={search} />
  {#if tasks?.length}
    <button type="button" class="clear choose small muted" aria-pressed={isChoosing()} onclick={() => (isChoosing() ? clearSelection() : startChoosing())}><Icon name="done" size={16} />Select</button>
    <button type="button" class="clear small muted" onclick={removeAll}><Icon name="trash" size={16} />{search.trim() ? 'Delete these' : 'Delete all'}</button>
  {/if}
</div>
{#each groups as [day, list] (day)}
  <h2>{formatPastDay(day, store.today)} <span class="muted small">{list?.length}</span></h2>
  <CompletedRows tasks={list ?? []} showProject={!projectId} />
{:else}
  {#if completed.missing}<Empty icon="offline" title="Not available right now" text="Completed tasks can be seen offline once you have opened this page before." />
  {:else if completed.searching}<Loading />
  {:else if tasks && search.trim()}<Empty mood="puzzled" title="Nothing found" text="Try fewer words. Tasks that repeat aren’t here, as they move on to their next date. Open one to see when it was last done." />
  {:else if tasks}<Empty icon="done" title="Nothing completed yet" text="Tasks you complete show up here, and can be brought back." />
  {:else}<Loading />{/if}
{/each}
{#if completed.hasMore}<button type="button" class="btn more" onclick={completed.more}>Show more</button>{/if}

<style>
  .top { display: flex; gap: 8px; }
  .top .field { flex: 1; min-width: 0; }
  .clear { display: flex; align-items: center; gap: 7px; flex: none; padding: 0 10px; border-radius: 8px; }
  .clear:hover { color: var(--danger); background: var(--bg-hover); }
  .choose:hover { color: var(--text); }
  .choose[aria-pressed='true'] { background: var(--accent-soft); color: var(--accent); }
  @media (max-width: 480px) { .top { flex-wrap: wrap; } .top .field { flex: 1 0 100%; } .clear { min-height: 40px; } }
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  h2 .small { font-weight: 400; margin-left: 3px; }
  .more { margin-top: 14px; }
</style>
