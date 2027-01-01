<script lang="ts">
  // Shows a task that isn't part of the state, as it was completed before.
  import { deleteTask, reopenTask } from '../lib/actions'
  import type { ApiError } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import { startChoosing } from '../lib/selection.svelte'
  import { project } from '../lib/store.svelte'
  import { load } from '../lib/sync.svelte'
  import { lookOf } from '../lib/looks.svelte'
  import { color, labelColor } from '../lib/theme.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import type { Comment, Task } from '../lib/types'
  import Inline from './Inline.svelte'
  import Icon from './Icon.svelte'
  import Linkify from './Linkify.svelte'
  import Modal from './Modal.svelte'
  import TaskActivity from './TaskActivity.svelte'
  import Loading from './Loading.svelte'

  let { id }: { id: string } = $props()

  let task = $state.raw<Task>()
  let comments = $state.raw<Comment[]>([])
  /** Whether it can be seen in the page behind this. */
  const listed = $derived(!!task && !!document.querySelector(`main [data-completed="${CSS.escape(id)}"]`))
  const where = $derived(task && project(task.project_id))

  $effect(() => {
    const path = `/tasks/${id}`
    load<Task>(path)
      .then(async (result) => {
        // An open one can only be from right before the state is loaded again.
        if (!result?.completed_at) {
          toast(result ? 'That task is open again' : 'That task can’t be opened without a connection')
          return openTask(null)
        }
        task = result
        comments = (await load<Comment[]>(`${path}/comments`).catch(showError)) ?? []
      })
      .catch((error) => {
        if ((error as ApiError).status === 404) toast('That task was deleted, or you have no access to it')
        else showError(error)
        openTask(null)
      })
  })
</script>

<Modal title="Completed task" look={where && lookOf(where)} width={560} onclose={() => openTask(null)}>
  {#if task}
    <div class="content">
      <h3><Inline text={task.content} name /></h3>
      <p class="muted small meta">
        <span>Completed {formatMoment(task.completed_at!)}</span>
        {#if where}<span><span class="dot" style:background={color(where.color)}></span><a href={where.is_inbox ? '/inbox' : `/project/${where.id}`}>{where.name}</a></span>{/if}
        {#each task.labels as label (label)}<span style:color={labelColor(label)}>@{label}</span>{/each}
      </p>
      {#if task.description}<div class="prose"><Linkify text={task.description} /></div>{/if}
      {#each comments as { id, user_name, content, created_at } (id)}
        <div class="comment">
          <strong>{user_name ?? 'Former user'}</strong> <span class="small muted">{formatMoment(created_at)}</span>
          <div class="prose"><Linkify text={content} /></div>
        </div>
      {/each}
      <TaskActivity {id} />
      <div class="row">
        <button type="button" class="btn" onclick={() => reopenTask({ ...task! })}><Icon name="repeat" size={16} />Reopen</button>
        {#if listed}<button type="button" class="btn" onclick={() => { startChoosing({ ...task! }); openTask(null) }}><Icon name="done" size={16} />Select</button>{/if}
        <button type="button" class="btn" onclick={() => { deleteTask({ ...task! }); openTask(null) }}><Icon name="trash" size={16} />Delete</button>
      </div>
    </div>
  {:else}<Loading />{/if}
</Modal>

<style>
  .content { display: grid; gap: 12px; padding: 6px 18px 18px; }
  h3 { margin: 0; font-size: 18px; overflow-wrap: anywhere; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 12px; }
  .meta > span { display: inline-flex; align-items: center; gap: 6px; }
  .prose { white-space: pre-wrap; overflow-wrap: anywhere; }
  .comment { padding-top: 10px; border-top: 1px solid var(--line-soft); }
  .btn { display: flex; align-items: center; gap: 7px; justify-self: start; }
</style>
