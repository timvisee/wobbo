<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte'
  import { ago } from '../lib/activity'
  import { draftOf, keepDraft } from '../lib/drafts'
  import { ago as daysAgo, describeRipeness, nextTurn, ripeness } from '../lib/chores'
  import { describeRule, formatMoment, formatSchedule, inText, localDate } from '../lib/dates'
  import { neighborsOf, onTaskOpened, onTasksClosed } from '../lib/neighbors'
  import { onFirstLine } from '../lib/caret'
  import { fitting, taskUrl, toTyped } from '../lib/references'
  import { hasLink, onListEnter, styles, toggleBox, nameOf } from '../lib/prose'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { go, openTask, route } from '../lib/router.svelte'
  import { addComment, completeForever, completeTask, deleteComment, deleteTask, duplicateTask, moveTasks, reopenTask, reorderTasks, setTurns, skipTurn, updateComment, updateTask, updateTasks, type TaskInput } from '../lib/actions'
  import { parse, recognized, reschedule, type Ignored } from '../lib/quickadd'
  import { toggleSelected } from '../lib/selection.svelte'
  import { ancestorsOf, blockerName, blockerOf, isShared, isWaiting, membersOf, mentioned, parseContext, person, project, schedule, store, subtasksOf, task as findTask, waitingFor } from '../lib/store.svelte'
  import { connection, loadComments, onSignedOut } from '../lib/sync.svelte'
  import { lookOf } from '../lib/looks.svelte'
  import { PRIORITY_NAMES, color, labelColor, priorityColor } from '../lib/theme.svelte'
  import { copy } from '../lib/clipboard'
  import { settings, uses } from '../lib/settings.svelte'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { announce, toast, undoLast } from '../lib/toasts.svelte'
  import { MAX_LEVELS, type Task } from '../lib/types'
  import { formatWait } from '../lib/waiting'
  import AddTask from './AddTask.svelte'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import AppBar from './AppBar.svelte'
  import Icon from './Icon.svelte'
  import Mentions from './Mentions.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Linkify from './Linkify.svelte'
  import Modal, { dialogs } from './Modal.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import Ripeness from './Ripeness.svelte'
  import TaskActivity from './TaskActivity.svelte'
  import TaskList from './TaskList.svelte'
  import TaskText from './TaskText.svelte'
  import TurnsMenu from './TurnsMenu.svelte'
  import { hint, isOff } from '../lib/shortcuts.svelte'
  import WaitMenu from './WaitMenu.svelte'

  let { task: given }: { task: Task } = $props()

  /** Opened from a link, instead of from the page behind it. See `openTask`. */
  const linked = history.state !== 'task'

  // Stays the same task while closing, when it isn't passed in anymore, so that
  // what was typed can still be saved.
  let latest = untrack(() => given)
  const { id: taskId } = latest
  const task = $derived.by(() => {
    if (given?.id === taskId) latest = given
    return latest
  })

  /** The other tasks that its name has links to. In the field, those are `&` and their name. */
  let refs = $state.raw(untrack(() => typedName(task.content).refs))
  const context = $derived(parseContext(task.project_id, !!task.parent_id, task, refs))
  // Only what is typed from now on has a meaning, not what was there already.
  // Clicking such a word to edit the name shouldn't change that either.
  let content = $state(untrack(() => typedName(task.content).text))
  let ignored = $state.raw<Ignored[]>(untrack(() => recognized(typedName(task.content).text, context)))
  const parsed = $derived(parse(content, { ...context, ignored }))
  let description = $state(untrack(() => task.description))
  let focused = $state<'content' | 'description' | null>(null)
  /** What was there before typing, as someone else may change it meanwhile. */
  let original = ''
  function edit(what: 'content' | 'description') {
    focused = what
    original = what === 'content' ? content : description
  }
  // Follow edits by others, but not while typing.
  const typed = $derived(typedName(task.content).text)
  $effect(() => {
    const next = task.content
    // Those that it mentions can get another name.
    void typed
    if (untrack(() => focused) !== 'content') untrack(() => showContent(next))
  })
  $effect(() => {
    const next = task.description
    if (untrack(() => focused) !== 'description') description = next
  })

  const where = $derived(project(task.project_id))
  const home = $derived(where?.is_inbox ? '/inbox' : `/project/${task.project_id}`)
  /** The start page has two addresses. */
  const isHere = $derived(route.path === home || (route.path === '/' && home === `/${settings().home}`))
  const section = $derived(store.sections.find(({ id }) => id === task.section_id))
  const assignee = $derived(task.assignee_id ? person(task.project_id, task.assignee_id) : undefined)
  const next = $derived(nextTurn(task, membersOf(task.project_id)))
  const ripe = $derived(task.completed_at ? null : ripeness(task, store.today))
  const author = $derived(task.created_by ? person(task.project_id, task.created_by) : undefined)
  const above = $derived(ancestorsOf(task))
  const subtasks = $derived(subtasksOf(task.id))
  const until = $derived(isWaiting(task) ? formatWait(task, store.today, blockerName) : '')
  const blocker = $derived(blockerOf(task))
  const held = $derived(waitingFor(task.id))
  let choosingWait = $state(false)

  function typedName(name: string) { return toTyped(name, mentioned) }
  function showContent(name: string) {
    const typed = typedName(name)
    content = typed.text
    refs = typed.refs
    ignored = recognized(typed.text, context)
  }
  // Also once someone else completed it, which takes it off the page. The server still has it then.
  function saveContent() {
    if (focused !== 'content') return
    focused = null
    if (content === original) return showContent(task.content)
    const { matches, priority, labels, project_id, section_id, assignee_id, wait_until, waits_for } = parsed
    const next = fitting(parsed.content)
    const input: TaskInput = {}
    // Typing only details, over the name, keeps the name.
    if (next && next !== task.content) input.content = next
    if (matches.some(({ kind }) => ['date', 'time', 'repeat'].includes(kind))) Object.assign(input, reschedule(schedule(task), parsed, store.today))
    if (priority) input.priority = priority
    if (labels.length) input.labels = [...new Set([...task.labels, ...labels])]
    if (project_id && project_id !== task.project_id) Object.assign(input, { project_id, section_id: section_id ?? null })
    else if (section_id) input.section_id = section_id
    if (assignee_id) input.assignee_id = assignee_id
    if (wait_until || waits_for) {
      const until = formatWait({ wait_until: wait_until ?? null, waits_for: waits_for ?? null }, store.today, (id) => findTask(id)?.content)
      updateTasks([task], () => ({ ...input, ...(wait_until && { wait_until }), ...(waits_for && { waits_for }) }), `hidden ${until}`)
    }
    else if (Object.keys(input).length) updateTask(task, input)
    showContent(next || task.content)
  }
  /** The page can go away without leaving the field, or stay after all. */
  function saveTyped() {
    const what = focused
    if (what === 'content') saveContent()
    if (what === 'description') saveDescription()
    if (what) edit(what)
    keepEdited()
    keepDraft(taskId, comment)
  }
  $effect(() => {
    // Before the warning about changes that aren't stored yet, which has to know about these.
    addEventListener('beforeunload', saveTyped, true)
    return () => removeEventListener('beforeunload', saveTyped, true)
  })
  function saveDescription() {
    if (focused !== 'description') return
    focused = null
    if (description === original) description = task.description
    else if (description.trim() !== task.description) updateTask(task, { description: description.trim() })
  }
  let name = $state<TaskText>()
  /** To the start of the description, which is only a field once it has the focus. */
  async function toDescription() {
    saveContent()
    edit('description')
    await tick()
    detail.querySelector<HTMLElement>('textarea.description')?.focus()
    detail.querySelector<HTMLTextAreaElement>('textarea.description')?.setSelectionRange(0, 0)
  }
  const moveToEnd = (element: HTMLTextAreaElement) => {
    element.focus()
    element.setSelectionRange(element.value.length, element.value.length)
  }

  const assign = (assignee_id: string | null) => updateTask(task, { assignee_id })

  async function copyLink() {
    toast((await copy(taskUrl(task.id))) ? 'Link copied' : 'Your browser refused to copy the link')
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
    saveComment()
    // Others would see it, so it's only sent when that is asked for.
    return keepDraft(taskId, comment)
  }
  // Nothing is left to do after that.
  let signedOut = false
  const onsignedout = () => {
    saveAll()
    signedOut = true
  }
  onSignedOut.add(onsignedout)
  // However it closes, also with the back button or because the task is gone.
  onDestroy(() => {
    onSignedOut.delete(onsignedout)
    if (signedOut) return
    const unsent = saveAll() && comment.trim()
    const from = $state.snapshot(task)
    // Until it's gone, the route and the tasks still are what they were.
    tick().then(async () => {
      if (unsent && findTask(taskId)) toast('Your comment isn’t sent yet', { action: { label: 'Open', run: () => openTask(taskId) } })
      else if (unsent) {
        // It was completed or deleted, maybe by someone else. When it can't be sent anymore, that offers to copy the text.
        const send = () => {
          keepDraft(taskId, '')
          addComment(from, unsent)
        }
        toast(`Your comment on “${nameOf(from)}” isn’t sent yet`, { action: { label: 'Send', run: send }, seconds: 20 })
      }
      if (route.task !== null) return
      onTasksClosed()
      if (!moved) return
      // Continue in the list at the last task that was open, after what the dialog does itself.
      await tick()
      document.querySelector<HTMLElement>(`main [data-task="${CSS.escape(taskId)}"] [data-open]`)?.focus()
    })
  })

  // The tasks before and after this one. The page behind it may still have to be drawn.
  const moved = onTaskOpened()
  let neighbors = $state.raw<ReturnType<typeof neighborsOf>>({})
  $effect(() => {
    void store.tasks
    tick().then(() => (neighbors = neighborsOf(taskId)))
  })
  /** One task after another shouldn't look like a window that closes and opens. */
  const calm = (element: HTMLElement) => { if (moved) element.closest('dialog')?.classList.add('still') }

  function complete() {
    if (task.completed_at) return reopenTask(task)
    completeTask(task)
    if (!task.recurrence && !task.parent_id) openTask(null)
  }

  async function removeComment(id: string, content: string) {
    const from = task
    const yes = await askFirst({ title: 'Delete this comment?', text: quoted(content), button: 'Delete comment', danger: true })
    if (yes && store.comments[from.id]?.some((comment) => comment.id === id)) deleteComment(from, id)
  }

  let dates: HTMLElement
  /** What it was when choosing a date started. Each choice is saved right away. */
  let scheduled: { task: Task; before: ReturnType<typeof schedule> } | undefined
  let choosingDate = $state(false)
  $effect(() => {
    if (choosingDate) return untrack(() => { scheduled = { task, before: { ...schedule(task) } } })
    untrack(() => {
      const from = scheduled
      scheduled = undefined
      const now = from && findTask(from.task.id)
      if (!now || JSON.stringify(schedule(now)) === JSON.stringify(from.before)) return
      toast('Task rescheduled', { undo: () => updateTask(now, from.before) })
    })
  })
  let detail: HTMLElement
  /** The same keys as in a list. */
  function onkeydown(event: KeyboardEvent) {
    const target = event.target as Element
    const inText = !!target.closest('input, textarea, select, [contenteditable], [popover]:not([role=status])')
    // The same as the button in the message, which is on top of this.
    if (event.key.toLowerCase() === 'z' && !inText && !event.defaultPrevented && !event.shiftKey && !event.altKey && !event.repeat && dialogs.length === 1 && (event.ctrlKey || event.metaKey || !isOff(event))) {
      if (undoLast()) event.preventDefault()
      return
    }
    if (isOff(event) || event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.repeat) return
    // Not when something else is on top of this.
    if (target.closest('input, textarea, select, [popover]') || dialogs.length > 1 || (target !== document.body && !target.closest('dialog')?.contains(detail))) return
    const { key } = event
    if (key === 'j' || key === 'k') {
      const id = key === 'j' ? neighbors.next : neighbors.previous
      if (id) openTask(id)
    } else if (key === 'e') complete()
    else if (key === 'd') dates.querySelector('button')?.click()
    else if (key >= '1' && key <= '4') updateTask(task, { priority: Number(key) })
    else return
    event.preventDefault()
  }
  /** Saves it. Stays in the dialog, or the keys would be for the page behind it. */
  const leaveField = () => detail.focus({ preventScroll: true })
  const select = () => {
    close()
    toggleSelected(taskId)
  }

  const comments = $derived(store.comments[task.id] ?? [])
  let comment = $state(draftOf(taskId))
  $effect(() => {
    // Others may change theirs too.
    void connection.loads
    void task.comment_count
    untrack(() => loadComments(task.id))
  })
  /** The comment that is being changed. */
  let editing = $state<{ id: string; text: string } | null>(null)
  let field = $state<HTMLTextAreaElement>()
  /** The field for it goes away, so go on at its button. */
  async function stopEditing() {
    const id = editing?.id
    saveComment()
    await tick()
    detail?.querySelector<HTMLElement>(`[data-comment="${CSS.escape(id ?? '')}"] [data-edit]`)?.focus()
  }
  function saveComment() {
    if (!editing) return
    const { id, text } = editing
    editing = null
    const before = comments.find((comment) => comment.id === id)
    if (before && text.trim() && text.trim() !== before.content) updateComment(task, id, text.trim())
  }
  /** Saves it, and leaves it open. */
  function keepEdited() {
    const open = editing
    saveComment()
    editing = open
  }
  /** Whether Enter is for sending. A touch screen has no other way to start a new line. */
  const sends = (event: KeyboardEvent) =>
    event.key === 'Enter' && !event.isComposing && (event.ctrlKey || event.metaKey || (!event.shiftKey && !matchMedia('(hover: none)').matches))
  function sendComment(event?: SubmitEvent) {
    event?.preventDefault()
    const text = comment.trim()
    if (!text) return
    comment = ''
    keepDraft(taskId, '')
    addComment(task, text)
    announce('Comment added')
    if (event) field?.focus()
  }
</script>

<svelte:window {onkeydown} onpagehide={saveTyped} />
<Modal title={nameOf(task)} look={where && lookOf(where)} bare full width={820} onclose={close}>
  <div class="app">{#if linked}<AppBar />{/if}</div>
  <div class="detail" tabindex="-1" bind:this={detail} {@attach calm}>
    <div class="head">
      {#if above.length}
        <nav class="above small" aria-label="Part of">
          {#each above as other (other.id)}<button type="button" class="link truncate" onclick={() => openTask(other.id)}>{nameOf(other)}</button><Icon name="right" size={12} />{/each}
        </nav>
      {/if}
      <div class="title">
        <button type="button" class={['check', { done: task.completed_at, waiting: isWaiting(task) }]} style:--color={priorityColor(task.priority)}
          aria-label={task.completed_at ? 'Reopen task' : 'Complete task'} onclick={complete}><Icon name="check" size={15} /></button>
        <TaskText bind:this={name} bind:value={content} bind:ignored {parsed} projectId={parsed.project_id ?? task.project_id} subtask={!!task.parent_id} shown={task.content} refers={{ self: task.id, waiting: uses('waiting') && !task.completed_at }} onleave={toDescription}
          onfocus={() => edit('content')} onblur={saveContent} onsubmit={leaveField} />
      </div>
      {#if isWaiting(task)}
        <div class="waits" role="note">
          <Icon name="wait" size={20} />
          <div class="grow">
            {#if blocker}
              <span class="small muted">Waiting for</span>
              <button type="button" title="Open this task" onclick={() => openTask(blocker.id)}><span class="circle" style:--color={priorityColor(blocker.priority)}></span><strong>{nameOf(blocker)}</strong><Icon name="right" size={16} /></button>
            {:else if blocker === null}<span>Waiting for a task in another project <span class="small muted">that you don’t have access to</span></span>
            {/if}
            {#if (task.wait_until ?? '') > store.today}<span>{blocker !== undefined ? 'And until' : 'Waiting until'} <strong>{inText(task.wait_until!, store.today)}</strong></span>
            {:else if blocker === undefined}<span>Waiting along with the task that this is part of</span>{/if}
          </div>
        </div>
      {/if}
      <div class="indent about">
        {#if focused === 'description' || !description}
          <textarea class="description" rows="2" maxlength="20000" placeholder="Description" aria-label="Description" data-mentions bind:value={description} {@attach styles}
            {@attach (element) => { if (untrack(() => focused) === 'description') moveToEnd(element) }}
            onfocus={() => edit('description')} onblur={saveDescription}
            onkeydown={(event) => { if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) leaveField(); else if (event.key === 'ArrowUp' && !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey && onFirstLine(event.currentTarget)) { event.preventDefault(); name?.focusEnd() } else if (!event.shiftKey) onListEnter(event) }}></textarea>
        {:else}
          <!-- Shown as text so that links work, turns into an editor on click. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="description prose" onclick={(event) => { if (!(event.target as Element).closest('a, input, button, label') && !getSelection()?.toString()) edit('description') }}><Linkify text={description} ontoggle={(line) => updateTask(task, { description: toggleBox(description, line) })} /></div>
          <!-- Clicking a link opens it, and there may be nothing else to click. Otherwise it's for the keyboard. -->
          <button type="button" class={['icon-btn change', { hides: !hasLink(description) }]} aria-label="Edit description" title="Edit description" onclick={() => edit('description')}><Icon name="edit" size={16} /></button>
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
          <div class="comment" data-comment={id}>
            <Avatar id={user_id ?? '0'} name={user_name ?? 'Former user'} size={28} />
            <div class="grow">
              <strong>{user_name ?? 'Former user'}</strong> <time class="small muted" datetime={new Date(created_at).toISOString()} title={formatMoment(created_at)}>{ago(created_at, Date.now(), store.today)}</time>
              {#if editing?.id === id}
                <textarea class="field" rows="1" maxlength="20000" aria-label="Edit comment" data-mentions bind:value={editing.text} {@attach styles} {@attach moveToEnd}
                  onkeydown={(event) => {
                    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); editing = { id, text: '' }; void stopEditing() }
                    else if (sends(event)) { event.preventDefault(); void stopEditing() } else onListEnter(event)
                  }}></textarea>
                <div class="save"><button type="button" class="btn primary" disabled={!editing.text.trim()} onclick={stopEditing}>Save</button><button type="button" class="btn" onclick={() => { editing = { id, text: '' }; void stopEditing() }}>Cancel</button></div>
              {:else}<div class="prose"><Linkify text={content} /></div>{/if}
            </div>
            {#if user_id === store.user?.id && editing?.id !== id}
              <button type="button" class="icon-btn" aria-label="Edit comment" data-edit onclick={() => { saveComment(); editing = { id, text: content } }}><Icon name="edit" size={16} /></button>
              <button type="button" class="icon-btn" aria-label="Delete comment"
                onclick={() => removeComment(id, content)}><Icon name="trash" size={16} /></button>
            {/if}
          </div>
        {/each}
        <form class="new-comment" onsubmit={sendComment}>
          <textarea class="field" rows="1" maxlength="20000" placeholder="Comment" aria-label="Comment" data-mentions bind:this={field} bind:value={comment} {@attach styles}
            onkeydown={(event) => {
              if (sends(event)) { event.preventDefault(); sendComment() } else onListEnter(event)
            }}></textarea>
          {#if comment.trim()}<button class="btn primary">Send</button>{/if}
        </form>
        <TaskActivity id={task.id} />
      </div>
    </div>
    <Mentions projectId={task.project_id} self={task.id} />

    <aside>
      {#snippet named(name: string)}<span class="visually-hidden">{name}: </span>{/snippet}
      <div class="corner">
        {#if neighbors.previous || neighbors.next}
          <div class="neighbors">
            <button type="button" class="icon-btn up" aria-label="Previous task" title={hint('Previous task', 'k')} disabled={!neighbors.previous} onclick={() => openTask(neighbors.previous!)}><Icon name="down" /></button>
            <button type="button" class="icon-btn" aria-label="Next task" title={hint('Next task', 'j')} disabled={!neighbors.next} onclick={() => openTask(neighbors.next!)}><Icon name="down" /></button>
          </div>
        {/if}
        <Popover label="Task actions">
          {#snippet button()}<Icon name="more" />{/snippet}
          {#snippet children(close)}
            <div {@attach () => () => (choosingWait = false)}>
            {#if choosingWait}<WaitMenu tasks={[task]} {close} />{:else}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <div class="menu" onclick={close}>
              {#if where && !isHere}<button type="button" onclick={() => go(home)}><Icon name={where.is_inbox ? 'inbox' : 'list'} size={16} />Go to {where.is_inbox ? 'the inbox' : 'project'}</button>{/if}
              <button type="button" onclick={copyLink}><Icon name="link" size={16} />Copy link</button>
              <button type="button" onclick={duplicate}><Icon name="copy" size={16} />Duplicate</button>
              {#if task.recurrence && !task.completed_at}<button type="button" title="It won’t repeat after this" onclick={() => { completeForever(task); if (!task.parent_id) openTask(null) }}><Icon name="done" size={16} />Complete for good</button>{/if}
              {#if !task.completed_at && (uses('waiting') || until)}<button type="button" onclick={(event) => { event.stopPropagation(); choosingWait = true }}><Icon name="wait" size={16} />Wait until…</button>{/if}
              {#if uses('templates')}<button type="button" onclick={() => (templateDialog.open = { save: task })}><Icon name="template" size={16} />Save as template…</button>{/if}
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
              onpick={(project_id, section_id) => { moveTasks([task], project_id, section_id); close() }} />
          {/snippet}
        </Popover>
      </div>
      <div bind:this={dates}>
        <h3>Date</h3>
        <Popover class="value" bind:open={choosingDate}>
          {#snippet button()}{@render named('Date')}
            <Icon name="calendar" size={16} />
            {#if ripe}<span class="ripe"><span>{describeRipeness(task, store.today)}</span><Ripeness {...ripe} /><span class="muted small">{describeRule(task.recurrence!)}, around {formatSchedule(task, store.today)}</span></span>
            {:else if task.due_date}<span>{formatSchedule(task, store.today)}{#if task.recurrence}<br /><span class="muted small">{describeRule(task.recurrence)}{#if task.last_done_at}, last done {daysAgo(localDate(task.last_done_at), store.today)}{/if}</span>{/if}</span>{:else}<span class="muted">Add date</span>{/if}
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
      <div class="tags">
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
            {#each held as other (other.id)}<li><button type="button" class="small" title={nameOf(other)} onclick={() => openTask(other.id)}><Icon name="wait" size={14} /><span class="truncate">{nameOf(other)}</span></button></li>{/each}
          </ul>
        </div>
      {/if}
      <p class="small muted added">Added {formatMoment(task.created_at)}{task.guest_name != null ? ` by ${task.guest_name ? `${task.guest_name} (guest)` : 'a guest'}` : author && isShared(task.project_id) ? ` by ${author.name}` : ''}</p>
    </aside>
  </div>
</Modal>

<style>
  .detail:focus { outline: none; }
  .detail { display: grid; grid-template: 'head side' auto 'rest side' 1fr / 1fr 240px; min-height: 440px; background: linear-gradient(to left, var(--bg-side) 240px, transparent 240px); }
  :global(dialog.still.still), :global(dialog.still.still)::backdrop { animation: none; }
  .head { grid-area: head; padding: 20px 18px 0; min-width: 0; }
  .rest { grid-area: rest; padding: 0 18px 20px; min-width: 0; }
  .title { display: flex; gap: 11px; margin-top: 4px; }
  .indent { padding-left: 33px; }
  .check { display: grid; place-items: center; flex: none; width: 22px; height: 22px; margin-top: 2px; border: 2px solid var(--color); border-radius: 50%; color: transparent; }
  .check.waiting { border-style: dashed; }
  .check { position: relative; }
  .check::after { content: ''; position: absolute; inset: -11px; }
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
  .about { display: flex; align-items: flex-start; }
  .about .description { flex: 1; min-width: 0; }
  .change { flex: none; }
  .change.hides:not(:focus-visible) { position: absolute; opacity: 0; pointer-events: none; }
  h3 { font-size: 13px; color: var(--muted); }
  .indent h3 { margin: 20px 0 4px; }
  .comment { display: flex; gap: 10px; padding: 7px 0; }
  .comment .field { margin-top: 3px; }
  .save { display: flex; gap: 8px; margin-top: 6px; }
  .comment .icon-btn + .icon-btn { margin-left: -8px; }
  .new-comment { display: flex; gap: 8px; align-items: flex-end; margin-top: 6px; }
  /* Stays in place next to a long task. */
  aside { grid-area: side; align-self: start; position: sticky; top: 0; max-height: calc(90dvh - 18px); overflow: hidden auto; padding: 14px; display: flex; flex-direction: column; gap: 13px; }
  .corner { display: flex; justify-content: flex-end; gap: 2px; margin: -4px -4px -6px; }
  .neighbors { display: flex; gap: 2px; margin: 0 auto 0 -4px; }
  .up { rotate: 180deg; }
  .neighbors :disabled { opacity: 0.35; }
  .above { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 4px; color: var(--muted); }
  .until { min-width: 0; overflow-wrap: anywhere; }
  .above .link { max-width: 200px; }
  aside :global(.value) { display: flex; align-items: center; gap: 8px; width: 100%; padding: 6px 8px; margin-left: -8px; border-radius: 6px; font-size: 14px; }
  aside :global(.value:hover) { background: var(--bg-hover); }
  .held { min-width: 0; }
  .held ul { list-style: none; margin: 2px -8px 0; padding: 0; max-height: 190px; overflow: auto; }
  .held button { display: flex; align-items: center; gap: 7px; width: 100%; padding: 4px 8px; border-radius: 6px; text-align: left; color: var(--muted); }
  .held button:hover { background: var(--bg-hover); color: var(--text); }
  .ripe { display: grid; gap: 4px; }
  .labels { display: flex; flex-wrap: wrap; gap: 0 8px; min-width: 0; overflow-wrap: anywhere; }
  @media (max-width: 760px) {
    .detail { grid-template: 'head' 'side' 'rest' / 1fr; align-content: start; padding-top: 48px; background: none; }
    .head { padding: 2px 16px 14px; }
    .rest { padding: 14px 16px 30px; }
    .rest .indent h3:first-child { margin-top: 0; }
    .rest .indent { padding-left: 0; }
    aside { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px 20px; max-height: none; overflow: visible; padding: 14px 16px; background: var(--bg-side); position: static; }
    .added, .held, .waiting, .tags { grid-column: 1 / -1; }
    /* A bar at the top. */
    /* Below those in the corner. */
    .app:has(:global(div)) { padding-top: 48px; }
    .app:has(:global(div)) + .detail { padding-top: 12px; }
    .corner { position: fixed; z-index: 1; inset: 0 0 auto; margin: 0; padding: 5px 8px; background: var(--bg-dialog); }
    .neighbors { margin-left: 0; }
    .corner :global(.icon-btn) { width: 38px; height: 38px; }
    .description { min-height: 24px; }
    aside :global(.value), .held button { padding-block: 9px; }
  }
</style>
