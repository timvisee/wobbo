<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import { describeRule, formatMoment, formatSchedule } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import {
    change, completeTask, deleteTask, isShared, person, project, reopenTask, reorderTasks, schedule, showError, store, subtasksOf, updateTask,
  } from '../lib/store.svelte'
  import { PRIORITY_NAMES, color, priorityColor } from '../lib/theme.svelte'
  import type { Comment, Task } from '../lib/types'
  import AddTask from './AddTask.svelte'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Linkify from './Linkify.svelte'
  import Modal from './Modal.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import TaskList from './TaskList.svelte'

  let { task }: { task: Task } = $props()

  let content = $state(untrack(() => task.content))
  let description = $state(untrack(() => task.description))
  let focused = $state<'content' | 'description' | null>(null)
  // Follow edits by others, but not while typing.
  $effect(() => {
    const next = task.content
    if (untrack(() => focused) !== 'content') content = next
  })
  $effect(() => {
    const next = task.description
    if (untrack(() => focused) !== 'description') description = next
  })

  const where = $derived(project(task.project_id))
  const section = $derived(store.sections.find(({ id }) => id === task.section_id))
  const assignee = $derived(task.assignee_id ? person(task.project_id, task.assignee_id) : undefined)
  const author = $derived(task.created_by ? person(task.project_id, task.created_by) : undefined)
  const parent = $derived(store.tasks.find(({ id }) => id === task.parent_id))
  const subtasks = $derived(subtasksOf(task.id))

  function saveContent() {
    focused = null
    const next = content.replace(/\s+/g, ' ').trim()
    if (next && next !== task.content) updateTask(task, { content: next })
    else content = task.content
  }
  function saveDescription() {
    focused = null
    if (description.trim() !== task.description) updateTask(task, { description: description.trim() })
  }
  const editDescription = (element: HTMLTextAreaElement) => {
    element.focus()
    element.setSelectionRange(element.value.length, element.value.length)
  }

  function close() {
    // Closing with the keyboard doesn't blur what is being edited.
    if (focused === 'content') saveContent()
    if (focused === 'description') saveDescription()
    if (comment.trim()) addComment()
    openTask(null)
  }

  let comments = $state<Comment[]>([])
  let comment = $state('')
  $effect(() => {
    void task.comment_count
    api<Comment[]>('GET', `/tasks/${task.id}/comments`)
      .then((result) => (comments = result))
      .catch(showError)
  })
  async function addComment(event?: SubmitEvent) {
    event?.preventDefault()
    const text = comment.trim()
    if (!text) return
    comment = ''
    if (!(await change('POST', `/tasks/${task.id}/comments`, { content: text }))) comment = text
  }
</script>

<Modal title={task.content} bare width={800} onclose={close}>
  <div class="detail">
    <div class="main">
      {#if parent}
        <button type="button" class="link small row" onclick={() => openTask(parent.id)}><Icon name="left" size={14} />{parent.content}</button>
      {/if}
      <div class="title">
        <button type="button" class={['check', { done: task.completed_at }]} style:--color={priorityColor(task.priority)}
          aria-label={task.completed_at ? 'Reopen task' : 'Complete task'}
          onclick={() => {
            if (task.completed_at) return reopenTask(task.id)
            completeTask(task)
            if (!task.recurrence && !task.parent_id) openTask(null)
          }}><Icon name="check" size={15} /></button>
        <textarea rows="1" aria-label="Task name" bind:value={content} onfocus={() => (focused = 'content')} onblur={saveContent}
          onkeydown={(event) => { if (event.key === 'Enter') { event.preventDefault(); event.currentTarget.blur() } }}></textarea>
      </div>
      <div class="indent">
        {#if focused === 'description' || !description}
          <textarea class="description" rows="2" placeholder="Description" aria-label="Description" bind:value={description}
            {@attach (element) => { if (untrack(() => focused) === 'description') editDescription(element) }}
            onfocus={() => (focused = 'description')} onblur={saveDescription}></textarea>
        {:else}
          <!-- Shown as text so that links work, turns into an editor on click. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
          <div class="description prose" tabindex="0" onfocus={(event) => { if (event.target === event.currentTarget) focused = 'description' }}
            onmousedown={(event) => { if ((event.target as Element).closest('a')) event.preventDefault() }}><Linkify text={description} /></div>
        {/if}

        {#if !task.parent_id}
          <h3>Subtasks {#if subtasks.length}<span class="muted">{subtasks.filter((child) => child.completed_at).length}/{subtasks.length}</span>{/if}</h3>
          <TaskList tasks={subtasks} ondrop={(ids) => reorderTasks(ids)} />
          <AddTask label="Add subtask" defaults={{ parent_id: task.id, project_id: task.project_id }} />
        {/if}

        <h3>Comments</h3>
        {#each comments as { id, user_id, user_name, content, created_at } (id)}
          <div class="comment">
            <Avatar id={user_id ?? '0'} name={user_name ?? 'Former user'} size={28} />
            <div class="grow">
              <strong>{user_name ?? 'Former user'}</strong> <span class="small muted">{formatMoment(created_at)}</span>
              <div class="prose"><Linkify text={content} /></div>
            </div>
            {#if user_id === store.user?.id}
              <button type="button" class="icon-btn" aria-label="Delete comment"
                onclick={() => confirm('Delete this comment?') && change('DELETE', `/comments/${id}`)}><Icon name="trash" size={16} /></button>
            {/if}
          </div>
        {/each}
        <form class="new-comment" onsubmit={addComment}>
          <textarea class="field" rows="1" placeholder="Comment" aria-label="Comment" bind:value={comment}
            onkeydown={(event) => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); addComment() } }}></textarea>
          {#if comment.trim()}<button class="btn primary">Send</button>{/if}
        </form>
      </div>
    </div>

    <aside>
      <button type="button" class="icon-btn close" aria-label="Close" onclick={close}><Icon name="close" /></button>
      <div>
        <h3>Project</h3>
        <Popover class="value">
          {#snippet button()}<span class="dot" style:background={color(where?.color ?? 'gray')}></span><span class="truncate">{where?.name}{section ? ` / ${section.name}` : ''}</span>{/snippet}
          {#snippet children(close)}
            <ProjectMenu projectId={task.project_id} sectionId={task.section_id}
              onpick={(project_id, section_id) => { updateTask(task, { project_id, section_id }); close() }} />
          {/snippet}
        </Popover>
      </div>
      <div>
        <h3>Date</h3>
        <Popover class="value">
          {#snippet button()}
            <Icon name="calendar" size={16} />
            {#if task.due_date}<span>{formatSchedule(task, store.today)}{#if task.recurrence}<br /><span class="muted small">{describeRule(task.recurrence)}</span>{/if}</span>{:else}<span class="muted">Add date</span>{/if}
          {/snippet}
          {#snippet children(close)}<DatePicker value={schedule(task)} onchange={(value) => updateTask(task, value)} {close} />{/snippet}
        </Popover>
      </div>
      {#if isShared(task.project_id)}
        <div>
          <h3>Assignee</h3>
          <Popover class="value">
            {#snippet button()}{#if assignee}<Avatar id={assignee.id} name={assignee.name} /><span class="truncate">{assignee.name}</span>{:else}<Icon name="user" size={16} /><span class="muted">Assign</span>{/if}{/snippet}
            {#snippet children(close)}<PersonMenu projectId={task.project_id} value={task.assignee_id} onpick={(assignee_id) => { updateTask(task, { assignee_id }); close() }} />{/snippet}
          </Popover>
        </div>
      {/if}
      <div>
        <h3>Priority</h3>
        <Popover class="value">
          {#snippet button()}<span style:color={priorityColor(task.priority)}><Icon name="flag" size={16} fill={task.priority < 4} /></span>{PRIORITY_NAMES[task.priority]}{/snippet}
          {#snippet children(close)}<PriorityMenu value={task.priority} onpick={(priority) => { updateTask(task, { priority }); close() }} />{/snippet}
        </Popover>
      </div>
      <div>
        <h3>Labels</h3>
        <Popover class="value">
          {#snippet button()}<Icon name="label" size={16} />{#if task.labels.length}<span>{task.labels.map((label) => `@${label}`).join(' ')}</span>{:else}<span class="muted">Add labels</span>{/if}{/snippet}
          {#snippet children()}<LabelMenu value={task.labels} onchange={(labels) => updateTask(task, { labels })} />{/snippet}
        </Popover>
      </div>
      <button type="button" class="value danger" onclick={() => { openTask(null); deleteTask(task) }}><Icon name="trash" size={16} />Delete task</button>
      <p class="small muted">Added {formatMoment(task.created_at)}{author && isShared(task.project_id) ? ` by ${author.name}` : ''}</p>
    </aside>
  </div>
</Modal>

<style>
  .detail { display: grid; grid-template-columns: 1fr 240px; min-height: 420px; }
  .main { padding: 20px 18px; min-width: 0; }
  .title { display: flex; gap: 11px; margin-top: 4px; }
  .indent { padding-left: 33px; }
  .check { display: grid; place-items: center; flex: none; width: 22px; height: 22px; margin-top: 2px; border: 2px solid var(--color); border-radius: 50%; color: transparent; }
  .check:hover { color: var(--color); }
  .check.done { background: var(--color); color: var(--bg); }
  textarea { width: 100%; resize: none; field-sizing: content; }
  .title textarea, .description { border: 0; background: none; padding: 0; outline: none; }
  .title textarea { font-size: 19px; font-weight: 650; line-height: 1.35; }
  .prose { white-space: pre-wrap; overflow-wrap: anywhere; }
  .description { display: block; margin-top: 4px; min-height: 44px; cursor: text; }
  h3 { font-size: 13px; color: var(--muted); }
  .indent h3 { margin: 20px 0 4px; }
  .comment { display: flex; gap: 10px; padding: 7px 0; }
  .new-comment { display: flex; gap: 8px; align-items: flex-end; margin-top: 6px; }
  aside { position: relative; background: var(--bg-side); padding: 18px 14px; display: flex; flex-direction: column; gap: 13px; }
  aside .close { position: absolute; top: 10px; right: 10px; }
  aside :global(.value) { display: flex; align-items: center; gap: 8px; width: 100%; padding: 6px 8px; margin-left: -8px; border-radius: 6px; font-size: 14px; }
  aside :global(.value:hover) { background: var(--bg-hover); }
  .danger { color: var(--danger); }
  @media (max-width: 760px) {
    .detail { grid-template-columns: 1fr; }
    .main { padding-right: 50px; }
    .detail .close { position: fixed; top: 18px; right: 18px; }
    aside { position: static; }
  }
</style>
