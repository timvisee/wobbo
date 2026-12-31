<script lang="ts" module>
  export interface Defaults {
    project_id?: string
    section_id?: string | null
    parent_id?: string
    due_date?: string | null
    priority?: number
    assignee_id?: string | null
    labels?: string[]
    /** Text to start with. */
    text?: string
    description?: string
  }
</script>

<script lang="ts">
  // Add a task. Details can be typed as text or picked with the buttons.
  import { onDestroy, tick, untrack } from 'svelte'
  import { nextTurn, repeating, turnsOf, type Repeat } from '../lib/chores'
  import { describeRule, formatSchedule, inText } from '../lib/dates'
  import { onListEnter } from '../lib/prose'
  import { parse, type Ignored } from '../lib/quickadd'
  import { addTask, addTasks } from '../lib/actions'
  import { openTask } from '../lib/router.svelte'
  import { inbox, isShared, membersOf, parseContext, person, project, store } from '../lib/store.svelte'
  import { announce, toast } from '../lib/toasts.svelte'
  import { PRIORITY_NAMES, color, priorityColor } from '../lib/theme.svelte'
  import type { Schedule, Task } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import TaskText from './TaskText.svelte'
  import TurnsMenu from './TurnsMenu.svelte'

  interface Props {
    defaults?: Defaults
    onclose: () => void
    onadded?: (task: Task) => void
    /** Called when it closes with text that wasn't added. */
    onunfinished?: (text: string, description: string) => void
    /** Without a border, for when it has a window of its own. */
    plain?: boolean
  }
  let { defaults = {}, onclose, onadded, onunfinished, plain = false }: Props = $props()

  let text = $state(untrack(() => defaults.text ?? ''))
  let description = $state(untrack(() => defaults.description ?? ''))
  let ignored = $state.raw<Ignored[]>([])
  let field: TaskText
  let about: HTMLTextAreaElement
  let form = $state<HTMLElement>()

  // Choices made with the buttons, which win over what was typed.
  let picked = $state<{
    schedule?: Schedule
    priority?: number
    location?: { project_id: string; section_id: string | null }
    assignee?: { id: string | null }
    turns?: string[]
    labels?: string[]
  }>({})

  const base = $derived(picked.location ?? { project_id: defaults.project_id ?? inbox().id, section_id: defaults.section_id ?? null })
  const parsed = $derived(
    parse(text, { ...parseContext(base.project_id, !!defaults.parent_id), ignored }),
  )
  const location = $derived.by(() => {
    const project_id = parsed.project_id ?? base.project_id
    const inherited = project_id === base.project_id ? base.section_id : null
    return { project_id, section_id: parsed.section_id ?? inherited }
  })
  const when = $derived<Schedule>(
    picked.schedule ?? {
      // Not today, as on that page, when it waits until later.
      due_date: parsed.due_date ?? (parsed.wait_until ? null : defaults.due_date) ?? null,
      due_time: parsed.due_time ?? null,
      recurrence: parsed.recurrence ?? null,
    },
  )
  const priority = $derived(picked.priority ?? parsed.priority ?? defaults.priority ?? 4)
  const assignee = $derived.by(() => {
    const id = picked.assignee ? picked.assignee.id : (parsed.assignee_id ?? defaults.assignee_id)
    return id ? person(location.project_id, id) : undefined
  })
  /** Only while it repeats, and everyone has access to the project. */
  const turns = $derived.by(() => {
    const people = turnsOf({ turns: picked.turns ?? [], recurrence: when.recurrence }, membersOf(location.project_id)).map(({ id }) => id)
    return people.length === picked.turns?.length ? people : []
  })
  const next = $derived(nextTurn({ turns, recurrence: when.recurrence, assignee_id: assignee?.id ?? null }, membersOf(location.project_id)))
  function takeTurns(ids: string[], repeat?: Repeat) {
    picked.turns = ids
    if (ids.length && !ids.includes(assignee?.id ?? '')) picked.assignee = { id: ids[0] }
    if (repeat) picked.schedule = repeating(when, repeat, store.today)
  }
  const labels = $derived([...new Set([...(picked.labels ?? defaults.labels ?? []), ...parsed.labels])])
  const where = $derived(project(location.project_id))
  const section = $derived(store.sections.find(({ id }) => id === location.section_id))

  onDestroy(() => {
    if (text.trim() || description.trim()) onunfinished?.(text, description)
  })

  /** The task as it is now. */
  const input = () => ({
      content: parsed.content,
      description,
      ...when,
      priority,
      labels,
      wait_until: parsed.wait_until ?? null,
      assignee_id: assignee?.id ?? null,
      ...(turns.length && { turns }),
      ...(defaults.parent_id ? { parent_id: defaults.parent_id } : location),
  })
  function reset() {
    // Stay open for the next one.
    text = description = ''
    ignored = []
    picked = picked.location ? { location: picked.location } : {}
    field.focus()
    // Each task pushes the form down.
    if (!plain) tick().then(() => form?.scrollIntoView({ block: 'nearest' }))
  }

  function submit() {
    if (separate) return addPasted()
    if (!parsed.content) return
    const task = addTask(input())
    onadded?.(task)
    // A subtask lights up right above this, which says enough.
    if (!defaults.parent_id) {
      // Say where it went when that isn't obvious.
      const place = task.project_id === defaults.project_id ? 'Task added' : `Added to ${where?.name}`
      const message = task.wait_until ? `${place}, hidden until ${inText(task.wait_until, store.today)}` : place
      toast(message, { icon: 'plus', action: { label: 'Open', run: () => { if (!text.trim()) onclose(); openTask(task.id) } } })
    } else announce('Subtask added')
    reset()
  }

  // Pasting a list offers to add every line as a task.

  const MAX_PASTED = 500
  let pasted = $state<string[]>([])
  let pastedText = $state('')
  /** Whether to add them one by one, as long as the text wasn't changed since. */
  const separate = $derived(pasted.length > 0 && text === pastedText)
  function onpaste(event: ClipboardEvent) {
    const lines = (event.clipboardData?.getData('text/plain') ?? '')
      .split('\n')
      // Without bullets, numbers and checkboxes.
      .map((line) => line.replace(/^\s*(?:(?:[-*•]|\d+[.)])\s+)?(?:\[[ x]?\]\s+)?/i, '').trim())
      .filter(Boolean)
    pasted = lines.length > 1 && !text.trim() ? lines.slice(0, MAX_PASTED) : []
    // Once the browser has put it in the field, which is after this.
    setTimeout(() => (pastedText = text))
  }
  function addPasted() {
    const lines = pasted
    pasted = []
    const inputs = lines.map((line) => {
      text = line
      const task = input()
      // Such as a line that is only a date.
      if (!task.content) task.content = line
      return task.content.length > 2000 ? { ...task, content: `${task.content.slice(0, 1990)}…`, description: task.content } : task
    })
    addTasks(inputs)
    reset()
    toast(`${inputs.length} tasks added`, { icon: 'plus' })
  }
</script>

<!-- What a button is for, once it shows what was chosen. -->
{#snippet named(name: string)}<span class="visually-hidden">{name}: </span>{/snippet}

<form class={['editor', { plain }]} bind:this={form} {@attach (element) => { if (!plain) element.scrollIntoView({ block: 'nearest' }) }} onsubmit={(event) => { event.preventDefault(); submit() }}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" onkeydown={(event) => {
    // Not when it closes something on top of this.
    if (event.key === 'Escape' && !event.defaultPrevented && !(event.target as Element).closest('[popover]')) { event.preventDefault(); onclose() }
  }}>
    <div class="name">
      <TaskText bind:this={field} bind:value={text} bind:ignored {parsed} projectId={location.project_id} subtask={!!defaults.parent_id}
        placeholder={defaults.parent_id ? 'Subtask' : 'Task, “Water plants every Sunday @home p2”'} autofocus onsubmit={() => submit()} onleave={() => about.focus()} {onpaste} />
    </div>
    {#if separate}
      <p class="pasted small">
        <span class="grow">These are {pasted.length} separate tasks.</span>
        <button type="button" class="link" onclick={() => { pasted = []; field.focus() }}>Keep as one</button>
      </p>
    {/if}
    <textarea class="description" rows="1" bind:this={about} maxlength="20000" bind:value={description} placeholder="Description" aria-label="Description"
      onkeydown={(event) => { if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) { event.preventDefault(); submit() } else if (event.key === 'ArrowUp' && !event.shiftKey && !about.selectionEnd) { event.preventDefault(); field.focus() } else if (!event.shiftKey) onListEnter(event) }}></textarea>
    <div class="pills">
      <Popover class="pill {when.due_date ? 'set' : ''}">
        {#snippet button()}
          <Icon name={when.recurrence ? 'repeat' : 'calendar'} size={15} />
          <span title={when.recurrence ? describeRule(when.recurrence) : undefined}>{#if when.due_date}{@render named('Date')}{/if}{formatSchedule(when, store.today) || 'Date'}</span>
        {/snippet}
        {#snippet children(close)}<DatePicker value={when} onchange={(change) => (picked.schedule = change(when))} {close} />{/snippet}
      </Popover>
      <Popover class="pill {priority < 4 ? 'set' : ''}">
        {#snippet button()}
          <span style:color={priority < 4 ? priorityColor(priority) : undefined}><Icon name="flag" size={15} fill={priority < 4} /></span>
          <span>{#if priority < 4}{@render named('Priority')}{/if}{priority < 4 ? PRIORITY_NAMES[priority] : 'Priority'}</span>
        {/snippet}
        {#snippet children(close)}<PriorityMenu value={priority} onpick={(value) => { picked.priority = value; close() }} />{/snippet}
      </Popover>
      <Popover class="pill {labels.length ? 'set' : ''}">
        {#snippet button()}<Icon name="label" size={15} /><span class="truncate">{#if labels.length}{@render named('Labels')}{/if}{labels.length ? labels.join(', ') : 'Labels'}</span>{/snippet}
        {#snippet children()}<LabelMenu value={labels} onchange={(labels) => (picked.labels = labels)} />{/snippet}
      </Popover>
      {#if isShared(location.project_id)}
        <Popover class="pill {assignee ? 'set' : ''}">
          {#snippet button()}
            {#if assignee}<Avatar id={assignee.id} name={assignee.name} size={18} /><span>{assignee.name}{#if next}, then {next.name}{/if}</span>{:else}<Icon name="user" size={15} /><span>Assign</span>{/if}
          {/snippet}
          {#snippet children(close)}<TurnsMenu task={{ project_id: location.project_id, assignee_id: assignee?.id ?? null, turns, recurrence: when.recurrence }}
              onpick={(id) => (picked.assignee = { id })} onturns={takeTurns} {close} />{/snippet}
        </Popover>
      {/if}
    </div>
  </div>
  <footer>
    {#if !defaults.parent_id}
      <Popover class="pill set">
        {#snippet button()}
          <span class="dot" style:background={color(where?.color ?? 'gray')}></span>
          <span class="truncate">{@render named('Project')}{where?.name}{section ? ` / ${section.name}` : ''}</span><Icon name="down" size={13} />
        {/snippet}
        {#snippet children(close)}
          <ProjectMenu projectId={location.project_id} sectionId={location.section_id}
            onpick={(project_id, section_id) => { picked.location = { project_id, section_id }; close() }} />
        {/snippet}
      </Popover>
    {/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={onclose}>Close</button>
      <button class="btn primary" disabled={!parsed.content}>{separate ? `Add ${pasted.length} tasks` : 'Add'}</button>
    </div>
  </footer>
</form>

<style>
  /* Clear of the bar at the bottom of a phone. */
  .editor { scroll-margin-bottom: 90px; border: 1px solid var(--line); border-radius: 10px; background: var(--bg-raised); }
  .plain { border: 0; }
  /* Within an open task, tell it apart from the task itself. */
  :global(dialog) .editor:not(.plain) { background: var(--bg-row); }
  .editor:focus-within { border-color: var(--muted); }
  .body { position: relative; padding: 11px 12px 10px; }
  textarea { display: block; width: 100%; border: 0; padding: 0; background: none; resize: none; outline: none; field-sizing: content; max-height: 200px; }
  .name { font-weight: 600; font-size: 16px; }
  .description { font-size: 14px; margin-top: 3px; }
  .pasted { display: flex; gap: 14px; margin: 7px 0 4px; }
  .pills { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
  .editor :global(.pill) { max-width: 100%; min-width: 0; }
  .buttons { display: flex; gap: 8px; margin-left: auto; }
  /* The buttons go below when both don't fit, as on a board. */
  footer { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 9px 12px; border-top: 1px solid var(--line); }
</style>
