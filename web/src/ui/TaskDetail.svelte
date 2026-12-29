<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { ago } from '../lib/activity'
  import { describeRipeness, nextTurn, ripeness } from '../lib/chores'
  import { describeRule, formatDate, formatMoment, formatSchedule } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import { addComment, completeForever, completeTask, deleteComment, deleteTask, duplicateTask, reopenTask, reorderTasks, setTurns, skipTurn, updateTask, updateTasks, type TaskInput } from '../lib/actions'
  import { parse, recognized, reschedule, type Ignored } from '../lib/quickadd'
  import { toggleSelected } from '../lib/selection.svelte'
  import { ancestorsOf, isShared, isWaiting, membersOf, parseContext, person, project, schedule, store, subtasksOf, task as findTask, waitingFor } from '../lib/store.svelte'
  import { loadComments, onSignedOut } from '../lib/sync.svelte'
  import { PRIORITY_NAMES, color, labelColor, priorityColor } from '../lib/theme.svelte'
  import { copy } from '../lib/clipboard'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { toast } from '../lib/toasts.svelte'
  import { MAX_LEVELS, type Task } from '../lib/types'
  import { formatWait } from '../lib/waiting'
  import AddTask from './AddTask.svelte'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Linkify from './Linkify.svelte'
  import Modal from './Modal.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import Ripeness from './Ripeness.svelte'
  import TaskActivity from './TaskActivity.svelte'
  import TaskList from './TaskList.svelte'
  import TaskText from './TaskText.svelte'
  import TurnsMenu from './TurnsMenu.svelte'
  import WaitMenu from './WaitMenu.svelte'

  let { task: given }: { task: Task } = $props()

  // Stays the same task while closing, when it isn't passed in anymore, so that
  // what was typed can still be saved.
  let latest = untrack(() => given)
  const { id: taskId } = latest
  const task = $derived.by(() => {
    if (given?.id === taskId) latest = given
    return latest
  })

  const context = $derived(parseContext(task.project_id, !!task.parent_id))
  // Only what is typed from now on has a meaning, not what was there already.
  // Clicking such a word to edit the name shouldn't change that either.
  let content = $state(untrack(() => task.content))
  let ignored = $state.raw<Ignored[]>(untrack(() => recognized(task.content, context)))
  const parsed = $derived(parse(content, { ...context, ignored }))
  let name: TaskText
  let description = $state(untrack(() => task.description))
  let focused = $state<'content' | 'description' | null>(null)
  // Follow edits by others, but not while typing.
  $effect(() => {
    const next = task.content
    if (untrack(() => focused) !== 'content') untrack(() => showContent(next))
  })
  $effect(() => {
    const next = task.description
    if (untrack(() => focused) !== 'description') description = next
  })

  const where = $derived(project(task.project_id))
  const section = $derived(store.sections.find(({ id }) => id === task.section_id))
  const assignee = $derived(task.assignee_id ? person(task.project_id, task.assignee_id) : undefined)
  const next = $derived(nextTurn(task, membersOf(task.project_id)))
  const ripe = $derived(task.completed_at ? null : ripeness(task, store.today))
  const author = $derived(task.created_by ? person(task.project_id, task.created_by) : undefined)
  const above = $derived(ancestorsOf(task))
  const subtasks = $derived(subtasksOf(task.id))
  const until = $derived(isWaiting(task) ? formatWait(task, store.today, (id) => { const other = findTask(id); return other && other.completed_at === null ? other.content : undefined }) : '')
  const blocker = $derived(task.waits_for ? store.tasks.find(({ id, completed_at }) => id === task.waits_for && completed_at === null) : undefined)
  const held = $derived(waitingFor(task.id))
  let choosingWait = $state(false)

  function showContent(text: string) {
    content = text
    ignored = recognized(text, context)
  }
  function saveContent() {
    if (focused !== 'content') return
    focused = null
    if (!findTask(taskId)) return
    const { content: next, matches, priority, labels, project_id, section_id, assignee_id, wait_until } = parsed
    const input: TaskInput = {}
    // Typing only details, over the name, keeps the name.
    if (next && next !== task.content) input.content = next
    if (matches.some(({ kind }) => ['date', 'time', 'repeat'].includes(kind))) Object.assign(input, reschedule(schedule(task), parsed, store.today))
    if (priority) input.priority = priority
    if (labels.length) input.labels = [...new Set([...task.labels, ...labels])]
    if (project_id && project_id !== task.project_id) Object.assign(input, { project_id, section_id: section_id ?? null })
    else if (section_id) input.section_id = section_id
    if (assignee_id) input.assignee_id = assignee_id
    if (wait_until) updateTasks([task], () => ({ ...input, wait_until }), `hidden until ${formatDate(wait_until, store.today)}`)
    else if (Object.keys(input).length) updateTask(task, input)
    showContent(next || task.content)
  }
  function saveDescription() {
    if (focused !== 'description') return
    focused = null
    if (findTask(taskId) && description.trim() !== task.description) updateTask(task, { description: description.trim() })
  }
  const editDescription = (element: HTMLTextAreaElement) => {
    element.focus()
    element.setSelectionRange(element.value.length, element.value.length)
  }

  const assign = (assignee_id: string | null) => updateTask(task, { assignee_id })

  async function copyLink() {
    toast((await copy(`${location.origin}/today?task=${task.id}`)) ? 'Link copied' : 'Your browser refused to copy the link')
  }
  function duplicate() {
    const copy = duplicateTask(task)
    toast('Task duplicated', { action: { label: 'Open', run: () => openTask(copy.id) } })
  }

  const close = () => openTask(null)
  function saveAll() {
    if (!store.user) return
    // Closing with the keyboard doesn't blur what is being edited.
    if (focused === 'content') saveContent()
    if (focused === 'description') saveDescription()
    sendComment()
  }
  onSignedOut.add(saveAll)
  // However it closes, also with the back button or because the task is gone.
  onDestroy(() => {
    onSignedOut.delete(saveAll)
    saveAll()
  })
  const select = () => {
    close()
    toggleSelected(taskId)
  }

  const comments = $derived(store.comments[task.id] ?? [])
  let comment = $state('')
  $effect(() => {
    void task.comment_count
    untrack(() => loadComments(task.id))
  })
  function sendComment(event?: SubmitEvent) {
    event?.preventDefault()
    const text = comment.trim()
    if (!text) return
    comment = ''
    addComment(task, text)
  }
</script>

<Modal title={task.content} bare full width={820} onclose={close}>
  <div class="detail">
    <div class="head">
      {#if above.length}
        <nav class="above small" aria-label="Part of">
          {#each above as { id, content } (id)}<button type="button" class="link truncate" onclick={() => openTask(id)}>{content}</button><Icon name="right" size={12} />{/each}
        </nav>
      {/if}
      <div class="title">
        <button type="button" class={['check', { done: task.completed_at, waiting: isWaiting(task) }]} style:--color={priorityColor(task.priority)}
          aria-label={task.completed_at ? 'Reopen task' : 'Complete task'}
          onclick={() => {
            if (task.completed_at) return reopenTask(task)
            completeTask(task)
            if (!task.recurrence && !task.parent_id) openTask(null)
          }}><Icon name="check" size={15} /></button>
        <TaskText bind:this={name} bind:value={content} bind:ignored {parsed} projectId={parsed.project_id ?? task.project_id} subtask={!!task.parent_id}
          onfocus={() => (focused = 'content')} onblur={saveContent} onsubmit={() => name.blur()} />
      </div>
      {#if isWaiting(task)}
        <div class="waits" role="note">
          <Icon name="wait" size={20} />
          <div class="grow">
            {#if blocker}
              <span class="small muted">Waiting for</span>
              <button type="button" title="Open this task" onclick={() => openTask(blocker.id)}><span class="circle" style:--color={priorityColor(blocker.priority)}></span><strong>{blocker.content}</strong><Icon name="right" size={16} /></button>
            {/if}
            {#if (task.wait_until ?? '') > store.today}<span>{blocker ? 'And until' : 'Waiting until'} <strong>{formatDate(task.wait_until!, store.today)}</strong></span>
            {:else if !blocker}<span>Waiting along with the task that this is part of</span>{/if}
          </div>
        </div>
      {/if}
      <div class="indent">
        {#if focused === 'description' || !description}
          <textarea class="description" rows="2" maxlength="20000" placeholder="Description" aria-label="Description" bind:value={description}
            {@attach (element) => { if (untrack(() => focused) === 'description') editDescription(element) }}
            onfocus={() => (focused = 'description')} onblur={saveDescription}></textarea>
        {:else}
          <!-- Shown as text so that links work, turns into an editor on click. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
          <div class="description prose" tabindex="0" onfocus={(event) => { if (event.target === event.currentTarget) focused = 'description' }}
            onmousedown={(event) => { if ((event.target as Element).closest('a')) event.preventDefault() }}><Linkify text={description} /></div>
        {/if}

      </div>
    </div>

    <div class="rest">
      <div class="indent">
        {#if subtasks.length}
          <h3>Subtasks <span class="muted">{subtasks.filter((child) => child.completed_at).length}/{subtasks.length}</span></h3>
          <TaskList tasks={subtasks} showWaiting ordered ondrop={(ids) => reorderTasks(ids)} />
        {/if}
        {#if above.length + 1 < MAX_LEVELS}
          <AddTask label="Add subtask" small defaults={{ parent_id: task.id, project_id: task.project_id }} />
        {/if}

        <h3>Comments</h3>
        {#each comments as { id, user_id, user_name, content, created_at } (id)}
          <div class="comment">
            <Avatar id={user_id ?? '0'} name={user_name ?? 'Former user'} size={28} />
            <div class="grow">
              <strong>{user_name ?? 'Former user'}</strong> <time class="small muted" datetime={new Date(created_at).toISOString()} title={formatMoment(created_at)}>{ago(created_at, Date.now(), store.today)}</time>
              <div class="prose"><Linkify text={content} /></div>
            </div>
            {#if user_id === store.user?.id}
              <button type="button" class="icon-btn" aria-label="Delete comment"
                onclick={() => confirm('Delete this comment?') && deleteComment(task, id)}><Icon name="trash" size={16} /></button>
            {/if}
          </div>
        {/each}
        <form class="new-comment" onsubmit={sendComment}>
          <textarea class="field" rows="1" maxlength="20000" placeholder="Comment" aria-label="Comment" bind:value={comment}
            onkeydown={(event) => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); sendComment() } }}></textarea>
          {#if comment.trim()}<button class="btn primary">Send</button>{/if}
        </form>
        <TaskActivity id={task.id} />
      </div>
    </div>

    <aside>
      {#snippet named(name: string)}<span class="visually-hidden">{name}: </span>{/snippet}
      <div class="corner">
        <Popover label="Task actions">
          {#snippet button()}<Icon name="more" />{/snippet}
          {#snippet children(close)}
            <div {@attach () => () => (choosingWait = false)}>
            {#if choosingWait}<WaitMenu tasks={[task]} {close} />{:else}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <div class="menu" onclick={close}>
              <button type="button" onclick={copyLink}><Icon name="link" size={16} />Copy link</button>
              <button type="button" onclick={duplicate}><Icon name="copy" size={16} />Duplicate</button>
              {#if task.recurrence && !task.completed_at}<button type="button" title="So that it won’t repeat another time" onclick={() => { completeForever(task); if (!task.parent_id) openTask(null) }}><Icon name="done" size={16} />Complete forever</button>{/if}
              {#if !task.completed_at}<button type="button" onclick={(event) => { event.stopPropagation(); choosingWait = true }}><Icon name="wait" size={16} />Wait until…</button>{/if}
              <button type="button" onclick={() => (templateDialog.open = { save: task })}><Icon name="template" size={16} />Save as template…</button>
              {#if !task.completed_at}<button type="button" onclick={select}><Icon name="check" size={16} />Select</button>{/if}
              {#if task.parent_id}
                <button type="button" onclick={() => updateTask(task, { parent_id: null })}><Icon name="subtasks" size={16} />Make a task of its own</button>
              {/if}
              <hr />
              <button type="button" class="danger" onclick={() => { deleteTask(task); openTask(null) }}><Icon name="trash" size={16} />Delete task</button>
            </div>
            {/if}
            </div>
          {/snippet}
        </Popover>
        <button type="button" class="icon-btn" aria-label="Close" onclick={close}><Icon name="close" /></button>
      </div>
      <div>
        <h3>Project</h3>
        <Popover class="value">
          {#snippet button()}{@render named('Project')}<span class="dot" style:background={color(where?.color ?? 'gray')}></span><span class="truncate">{where?.name}{section ? ` / ${section.name}` : ''}</span>{/snippet}
          {#snippet children(close)}
            <ProjectMenu projectId={task.project_id} sectionId={task.section_id}
              onpick={(project_id, section_id) => { updateTask(task, { project_id, section_id }); close() }} />
          {/snippet}
        </Popover>
      </div>
      <div>
        <h3>Date</h3>
        <Popover class="value">
          {#snippet button()}{@render named('Date')}
            <Icon name="calendar" size={16} />
            {#if ripe}<span class="ripe"><span>{describeRipeness(task, store.today)}</span><Ripeness {...ripe} /><span class="muted small">{describeRule(task.recurrence!)}, around {formatSchedule(task, store.today)}</span></span>
            {:else if task.due_date}<span>{formatSchedule(task, store.today)}{#if task.recurrence}<br /><span class="muted small">{describeRule(task.recurrence)}</span>{/if}</span>{:else}<span class="muted">Add date</span>{/if}
          {/snippet}
          {#snippet children(close)}<DatePicker value={schedule(task)} onchange={(change) => updateTask(task, change(schedule(task)))} {close} />{/snippet}
        </Popover>
      </div>
      {#if until}
        <div class="waiting">
          <h3>Waiting</h3>
          <Popover class="value">
            {#snippet button()}{@render named('Waiting')}<Icon name="wait" size={16} /><span class="until">{until[0].toUpperCase() + until.slice(1)}</span>{/snippet}
            {#snippet children(close)}<WaitMenu tasks={[task]} {close} />{/snippet}
          </Popover>
        </div>
      {/if}
      {#if isShared(task.project_id)}
        <div>
          <h3>{next ? 'Turn' : 'Assignee'}</h3>
          <Popover class="value">
            {#snippet button()}{@render named(next ? 'Turn' : 'Assignee')}{#if assignee}<Avatar id={assignee.id} name={assignee.name} /><span class="truncate">{assignee.name}{#if next}<br /><span class="muted small">then {next.name}</span>{/if}</span>{:else}<Icon name="user" size={16} /><span class="muted">Assign</span>{/if}{/snippet}
            {#snippet children(close)}
              <TurnsMenu {task} onpick={assign} onturns={(turns, repeat) => setTurns(task, turns, repeat)} onskip={() => skipTurn(task)} {close} />
            {/snippet}
          </Popover>
        </div>
      {/if}
      <div>
        <h3>Priority</h3>
        <Popover class="value">
          {#snippet button()}{@render named('Priority')}<span style:color={priorityColor(task.priority)}><Icon name="flag" size={16} fill={task.priority < 4} /></span>{PRIORITY_NAMES[task.priority]}{/snippet}
          {#snippet children(close)}<PriorityMenu value={task.priority} onpick={(priority) => { updateTask(task, { priority }); close() }} />{/snippet}
        </Popover>
      </div>
      <div>
        <h3>Labels</h3>
        <Popover class="value">
          {#snippet button()}{@render named('Labels')}<Icon name="label" size={16} />{#if task.labels.length}<span class="labels">{#each task.labels as label (label)}<span style:color={labelColor(label)}>@{label}</span>{/each}</span>{:else}<span class="muted">Add labels</span>{/if}{/snippet}
          {#snippet children()}<LabelMenu value={task.labels} onchange={(labels) => updateTask(task, { labels })} />{/snippet}
        </Popover>
      </div>
      {#if held.length}
        <div class="held">
          <h3 id="held-{task.id}">Waiting for this <span class="muted">{held.length}</span></h3>
          <ul aria-labelledby="held-{task.id}">
            {#each held as { id, content } (id)}<li><button type="button" class="small" title={content} onclick={() => openTask(id)}><Icon name="wait" size={14} /><span class="truncate">{content}</span></button></li>{/each}
          </ul>
        </div>
      {/if}
      <p class="small muted added">Added {formatMoment(task.created_at)}{task.guest_name != null ? ` by ${task.guest_name ? `${task.guest_name} (guest)` : 'a guest'}` : author && isShared(task.project_id) ? ` by ${author.name}` : ''}</p>
    </aside>
  </div>
</Modal>

<style>
  .detail { display: grid; grid-template: 'head side' auto 'rest side' 1fr / 1fr 240px; min-height: 440px; }
  .head { grid-area: head; padding: 20px 18px 0; min-width: 0; }
  .rest { grid-area: rest; padding: 0 18px 20px; min-width: 0; }
  .title { display: flex; gap: 11px; margin-top: 4px; }
  .indent { padding-left: 33px; }
  .check { display: grid; place-items: center; flex: none; width: 22px; height: 22px; margin-top: 2px; border: 2px solid var(--color); border-radius: 50%; color: transparent; }
  .check.waiting { border-style: dashed; }
  .check { position: relative; }
  .check::after { content: ''; position: absolute; inset: -9px; }
  .waits { display: flex; align-items: center; gap: 12px; margin: 12px 0 10px; padding: 9px 12px; border: 1px dashed color-mix(in srgb, var(--accent) 50%, var(--line)); border-radius: 10px; background: var(--accent-soft); }
  .waits > :global(svg) { flex: none; color: var(--accent); }
  .waits .grow { display: grid; justify-items: start; gap: 1px; min-width: 0; }
  .waits button { display: flex; align-items: center; gap: 8px; max-width: 100%; margin-left: -6px; padding: 3px 6px; border-radius: 6px; text-align: left; }
  .waits button:hover { background: var(--bg-hover); }
  .waits button :global(svg) { flex: none; }
  .waits strong { min-width: 0; overflow-wrap: anywhere; }
  .circle { flex: none; width: 14px; height: 14px; border: 2px solid var(--color); border-radius: 50%; }
  @media (hover: hover) { .check:hover { color: var(--color); } }
  .check.done { background: var(--color); color: var(--bg); }
  textarea { width: 100%; resize: none; field-sizing: content; }
  .description { border: 0; background: none; padding: 0; outline: none; }
  .title { font-size: 19px; font-weight: 650; line-height: 1.35; }
  .prose { white-space: pre-wrap; overflow-wrap: anywhere; }
  .description { display: block; margin-top: 4px; min-height: 44px; cursor: text; }
  h3 { font-size: 13px; color: var(--muted); }
  .indent h3 { margin: 20px 0 4px; }
  .comment { display: flex; gap: 10px; padding: 7px 0; }
  .new-comment { display: flex; gap: 8px; align-items: flex-end; margin-top: 6px; }
  aside { grid-area: side; position: relative; background: var(--bg-side); padding: 18px 14px; display: flex; flex-direction: column; gap: 13px; }
  .corner { display: flex; gap: 2px; position: absolute; top: 10px; right: 10px; }
  .above { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 4px; color: var(--muted); }
  .until { min-width: 0; overflow-wrap: anywhere; }
  .above .link { max-width: 200px; }
  aside :global(.value) { display: flex; align-items: center; gap: 8px; width: 100%; padding: 6px 8px; margin-left: -8px; border-radius: 6px; font-size: 14px; }
  aside :global(.value:hover) { background: var(--bg-hover); }
  .held { min-width: 0; }
  .held ul { list-style: none; margin: 2px 0 0; padding: 0; max-height: 190px; overflow: auto; }
  .held button { display: flex; align-items: center; gap: 7px; width: calc(100% + 8px); margin-left: -8px; padding: 4px 8px; border-radius: 6px; text-align: left; color: var(--muted); }
  .held button:hover { background: var(--bg-hover); color: var(--text); }
  .ripe { display: grid; gap: 4px; }
  .labels { display: flex; flex-wrap: wrap; gap: 0 8px; min-width: 0; overflow-wrap: anywhere; }
  @media (max-width: 760px) {
    .detail { grid-template: 'head' 'side' 'rest' / 1fr; align-content: start; }
    .head { padding: 14px 16px; }
    /* Leaves room for the buttons in the corner. */
    .above, .title { padding-right: 80px; }
    .rest { padding: 14px 16px 30px; }
    .rest .indent h3:first-child { margin-top: 0; }
    .rest .indent { padding-left: 0; }
    aside { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px 20px; padding: 14px 16px; position: static; }
    .added, .held, .waiting { grid-column: 1 / -1; }
    .corner { position: fixed; z-index: 2; border-radius: 8px; background: var(--bg-raised); }
    .corner :global(.icon-btn) { width: 38px; height: 38px; }
    .description { min-height: 24px; }
    aside :global(.value), .held button { padding-block: 9px; }
  }
</style>
