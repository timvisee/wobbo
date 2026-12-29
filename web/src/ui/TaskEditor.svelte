<script lang="ts" module>
  export interface Defaults {
    project_id?: string
    section_id?: string | null
    parent_id?: string
    due_date?: string
    assignee_id?: string
    labels?: string[]
    /** Text to start with. */
    text?: string
  }
</script>

<script lang="ts">
  // Add a task. Details can be typed as text or picked with the buttons.
  import { untrack } from 'svelte'
  import { describeRule, formatSchedule } from '../lib/dates'
  import { parse } from '../lib/quickadd'
  import { addTask } from '../lib/actions'
  import { openTask } from '../lib/router.svelte'
  import { inbox, isShared, parseContext, person, project, store } from '../lib/store.svelte'
  import { toast } from '../lib/toasts.svelte'
  import { PRIORITY_NAMES, color, priorityColor } from '../lib/theme.svelte'
  import type { Schedule } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import TaskText from './TaskText.svelte'

  let { defaults = {}, onclose }: { defaults?: Defaults; onclose: () => void } = $props()

  let text = $state(untrack(() => defaults.text ?? ''))
  let description = $state('')
  let ignored = $state<string[]>([])
  let input: TaskText

  // Choices made with the buttons, which win over what was typed.
  let picked = $state<{
    schedule?: Schedule
    priority?: number
    location?: { project_id: string; section_id: string | null }
    assignee?: { id: string | null }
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
      due_date: parsed.due_date ?? defaults.due_date ?? null,
      due_time: parsed.due_time ?? null,
      recurrence: parsed.recurrence ?? null,
    },
  )
  const priority = $derived(picked.priority ?? parsed.priority ?? 4)
  const assignee = $derived.by(() => {
    const id = picked.assignee ? picked.assignee.id : (parsed.assignee_id ?? defaults.assignee_id)
    return id ? person(location.project_id, id) : undefined
  })
  const labels = $derived([...new Set([...(picked.labels ?? defaults.labels ?? []), ...parsed.labels])])
  const where = $derived(project(location.project_id))
  const section = $derived(store.sections.find(({ id }) => id === location.section_id))

  function submit(quiet = false) {
    if (!parsed.content) return
    const task = addTask({
      content: parsed.content,
      description,
      ...when,
      priority,
      labels,
      assignee_id: assignee?.id ?? null,
      ...(defaults.parent_id ? { parent_id: defaults.parent_id } : location),
    })
    if (!quiet && !defaults.parent_id) {
      // Say where it went when that isn't obvious.
      const message = task.project_id === defaults.project_id ? 'Task added' : `Added to ${where?.name}`
      toast(message, { action: { label: 'Open', run: () => { if (!text.trim()) onclose(); openTask(task.id) } } })
    }
    // Stay open for the next one.
    text = description = ''
    ignored = []
    picked = picked.location ? { location: picked.location } : {}
    input.focus()
  }

  // Pasting a list offers to add every line as a task.

  let pasted = $state<string[]>([])
  function onpaste(event: ClipboardEvent) {
    const lines = (event.clipboardData?.getData('text/plain') ?? '')
      .split('\n')
      // Without bullets, numbers and checkboxes.
      .map((line) => line.replace(/^\s*(?:[-*•]|\d+[.)])?\s*(?:\[[ x]?\]\s+)?/i, '').trim())
      .filter(Boolean)
    pasted = lines.length > 1 && !text.trim() ? lines.slice(0, 100) : []
  }
  function addPasted() {
    const lines = pasted
    pasted = []
    for (const line of lines) {
      text = line
      submit(true)
    }
    toast(`${lines.length} tasks added`)
  }
</script>

<form class="editor" onsubmit={(event) => { event.preventDefault(); submit() }}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" onkeydown={(event) => {
    if (event.key === 'Escape' && !event.defaultPrevented) { event.preventDefault(); onclose() }
  }}>
    <div class="name">
      <TaskText bind:this={input} bind:value={text} bind:ignored {parsed} projectId={location.project_id} subtask={!!defaults.parent_id}
        placeholder={defaults.parent_id ? 'Subtask' : 'Task, “Water plants every Sunday @home p2”'} autofocus onsubmit={() => submit()} {onpaste} />
    </div>
    {#if pasted.length && text}
      <p class="pasted small">
        <button type="button" class="link" onclick={addPasted}>Add {pasted.length} separate tasks</button>
        <button type="button" class="muted" onclick={() => { pasted = []; input.focus() }}>Keep as one</button>
      </p>
    {/if}
    <textarea class="description" rows="1" maxlength="20000" bind:value={description} placeholder="Description" aria-label="Description"
      onkeydown={(event) => { if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) { event.preventDefault(); submit() } }}></textarea>
    <div class="pills">
      <Popover class="pill {when.due_date ? 'set' : ''}">
        {#snippet button()}
          <Icon name={when.recurrence ? 'repeat' : 'calendar'} size={15} />
          <span title={when.recurrence ? describeRule(when.recurrence) : undefined}>{formatSchedule(when, store.today) || 'Date'}</span>
        {/snippet}
        {#snippet children(close)}<DatePicker value={when} onchange={(value) => (picked.schedule = value)} {close} />{/snippet}
      </Popover>
      <Popover class="pill {priority < 4 ? 'set' : ''}">
        {#snippet button()}
          <span style:color={priority < 4 ? priorityColor(priority) : undefined}><Icon name="flag" size={15} fill={priority < 4} /></span>
          <span>{priority < 4 ? PRIORITY_NAMES[priority] : 'Priority'}</span>
        {/snippet}
        {#snippet children(close)}<PriorityMenu value={priority} onpick={(value) => { picked.priority = value; close() }} />{/snippet}
      </Popover>
      <Popover class="pill {labels.length ? 'set' : ''}">
        {#snippet button()}<Icon name="label" size={15} /><span class="truncate">{labels.length ? labels.join(', ') : 'Labels'}</span>{/snippet}
        {#snippet children()}<LabelMenu value={labels} onchange={(labels) => (picked.labels = labels)} />{/snippet}
      </Popover>
      {#if isShared(location.project_id)}
        <Popover class="pill {assignee ? 'set' : ''}">
          {#snippet button()}
            {#if assignee}<Avatar id={assignee.id} name={assignee.name} size={18} /><span>{assignee.name}</span>{:else}<Icon name="user" size={15} /><span>Assign</span>{/if}
          {/snippet}
          {#snippet children(close)}<PersonMenu projectId={location.project_id} value={assignee?.id ?? null} onpick={(id) => { picked.assignee = { id }; close() }} />{/snippet}
        </Popover>
      {/if}
    </div>
  </div>
  <footer>
    {#if !defaults.parent_id}
      <Popover class="pill set">
        {#snippet button()}
          <span class="dot" style:background={color(where?.color ?? 'gray')}></span>
          <span class="truncate">{where?.name}{section ? ` / ${section.name}` : ''}</span><Icon name="down" size={13} />
        {/snippet}
        {#snippet children(close)}
          <ProjectMenu projectId={location.project_id} sectionId={location.section_id}
            onpick={(project_id, section_id) => { picked.location = { project_id, section_id }; close() }} />
        {/snippet}
      </Popover>
    {/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={onclose}>Close</button>
      <button class="btn primary" disabled={!parsed.content}>Add</button>
    </div>
  </footer>
</form>

<style>
  .editor { border: 1px solid var(--line); border-radius: 10px; background: var(--bg-raised); }
  :global(dialog) .editor { border: 0; }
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
