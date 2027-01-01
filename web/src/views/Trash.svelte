<script lang="ts">
  import { nameOf } from '../lib/prose'
  import { givesFocusBack } from '../lib/focus'
  import { resumeKeys } from '../lib/keys'
  import { restoreTask } from '../lib/actions'
  import { formatPastDay, localDate } from '../lib/dates'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { openTask } from '../lib/router.svelte'
  import { project, store } from '../lib/store.svelte'
  import { connection, load, request } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import { color } from '../lib/theme.svelte'
  import type { Task } from '../lib/types'
  import Empty from '../ui/Empty.svelte'
  import Inline from '../ui/Inline.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  /** A deleted task, followed by its subtasks. */
  interface Trashed { id: string; deleted_at: number; tasks: Task[] }

  let loaded = $state.raw<Trashed[]>()
  let missing = $state(false)
  // What was restored on this device may not have reached the server yet.
  const present = $derived(new Set(store.tasks.map(({ id }) => id)))
  const trash = $derived(
    loaded
      ?.filter(({ id }) => !present.has(id))
      .map((item) => ({ ...item, task: item.tasks[0], subtasks: item.tasks.length - 1, where: project(item.tasks[0].project_id) })),
  )
  const groups = $derived(Object.entries(Object.groupBy(trash ?? [], ({ deleted_at }) => localDate(deleted_at))))

  const refresh = () =>
    load<Trashed[]>('/trash')
      .then((result) => {
        if (result) loaded = result
        missing = !result && !loaded
      })
      .catch((error) => {
        missing = !loaded
        showError(error)
      })
  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    void connection.loads
    refresh()
  })

  function restore({ tasks }: Trashed) {
    restoreTask(tasks)
    toast(`Restored to ${project(tasks[0].project_id)?.name ?? 'its project'}`, { action: { label: 'Open', run: () => openTask(tasks[0].id) } })
  }
  async function remove({ id, tasks }: Trashed) {
    if (!(await askFirst({ title: `Delete ${quoted(nameOf(tasks[0]))} for good?`, text: 'This can’t be undone.', button: 'Delete task', danger: true }))) return
    await request('DELETE', `/trash/${id}`)
    refresh()
  }
  async function empty() {
    if (!(await askFirst({ title: 'Empty the trash?', text: 'Everything in it is deleted for good, also what others deleted in projects you share. This can’t be undone.', button: 'Empty trash', danger: true }))) return
    if (await request('DELETE', '/trash')) refresh()
  }

  const days = $derived(store.server.keep_deleted_days === 1 ? '1 day' : `${store.server.keep_deleted_days} days`)
</script>

<div class="page">
  <header>
    <h1>Trash</h1>
    {#if trash?.length}<button type="button" class="btn danger" onclick={empty}>Empty trash</button>{/if}
  </header>
  {#if trash?.length}<p class="muted small">Deleted tasks are kept for {days}, along with their subtasks and comments.</p>{/if}
  {#each groups as [day, list] (day)}
    <h2>{formatPastDay(day, store.today)}</h2>
    <ul>
      {#each list ?? [] as item (item.id)}
        {@render row(item)}
      {/each}
    </ul>
  {:else}
    {#if missing}<Empty icon="offline" title="Not available right now" text="The trash can be seen offline once you have opened this page before." />
    {:else if trash}<Empty icon="trash" title="The trash is empty" text="Tasks you delete are kept here for {days}, so you can bring them back." />
    {:else}<Loading />{/if}
  {/each}
</div>

{#snippet row({ task, subtasks, where, ...item }: NonNullable<typeof trash>[number])}
  <li class="row" {@attach givesFocusBack}>
    <div class="grow">
      <span class={['content', { done: task.completed_at }]}><Inline text={task.content} name /></span>
      <span class="small muted meta">
        {#if where}<span class="dot" style:background={color(where.color)}></span>{where.name}{/if}
        {#if subtasks}<Icon name="subtasks" size={13} />{subtasks} {subtasks === 1 ? 'subtask' : 'subtasks'}{/if}
      </span>
    </div>
    <button type="button" class="btn" aria-label="Restore {nameOf(task)}" onclick={() => { restore(item); void resumeKeys() }}>Restore</button>
    <button type="button" class="icon-btn" title="Delete for good" aria-label="Delete {nameOf(task)} for good" onclick={() => remove(item)}><Icon name="trash" /></button>
  </li>
{/snippet}

<style>
  h2 { padding: 6px 2px; margin-top: 14px; border-bottom: 1px solid var(--line); }
  li { padding: 9px 2px; border-bottom: 1px solid var(--line-soft); }
  .content { display: block; overflow-wrap: anywhere; }
  .done { text-decoration: line-through; color: var(--muted); }
  .meta { display: flex; align-items: center; gap: 6px; }
  .meta .dot { width: 8px; height: 8px; }
</style>
