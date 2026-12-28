<script lang="ts" module>
  export interface Defaults {
    project_id?: string
    section_id?: string | null
    parent_id?: string
    due_date?: string
    assignee_id?: string
    labels?: string[]
  }
</script>

<script lang="ts">
  // Add a task. Details can be typed as text or picked with the buttons.
  import { flushSync } from 'svelte'
  import { describeRule, formatSchedule } from '../lib/dates'
  import { parse } from '../lib/quickadd'
  import { activeProjects, addTask, allLabels, inbox, isShared, membersOf, person, project, sectionsOf, store, toast } from '../lib/store.svelte'
  import { PRIORITY_NAMES, color, priorityColor } from '../lib/theme.svelte'
  import type { Schedule } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'

  let { defaults = {}, onclose }: { defaults?: Defaults; onclose: () => void } = $props()

  let text = $state('')
  let description = $state('')
  let ignored = $state<string[]>([])
  let saving = $state(false)
  let input: HTMLTextAreaElement

  // Choices made with the buttons, which win over what was typed.
  let picked = $state<{
    schedule?: Schedule
    priority?: number
    location?: { project_id: string; section_id: string | null }
    assignee?: { id: string | null }
  }>({})

  const clock = () => new Date().toTimeString().slice(0, 5)
  const base = $derived(picked.location ?? { project_id: defaults.project_id ?? inbox().id, section_id: defaults.section_id ?? null })
  const parsed = $derived(
    parse(text, {
      today: store.today,
      now: clock(),
      projects: defaults.parent_id ? [] : activeProjects(),
      sections: defaults.parent_id ? [] : store.sections,
      people: membersOf,
      projectId: base.project_id,
      ignored,
    }),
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
  const where = $derived(project(location.project_id))
  const section = $derived(store.sections.find(({ id }) => id === location.section_id))

  async function submit() {
    if (!parsed.content || saving) return
    saving = true
    const task = await addTask({
      content: parsed.content,
      description,
      ...when,
      priority,
      labels: [...new Set([...(defaults.labels ?? []), ...parsed.labels])],
      assignee_id: assignee?.id ?? null,
      ...(defaults.parent_id ? { parent_id: defaults.parent_id } : location),
    })
    saving = false
    if (!task) return
    // Say where it went when that isn't obvious.
    if (!defaults.parent_id && task.project_id !== defaults.project_id) toast(`Added to ${where?.name}`)
    // Stay open for the next one.
    text = description = ''
    ignored = []
    picked = picked.location ? { location: picked.location } : {}
    input.focus()
  }

  // Suggestions for the word at the cursor.

  let caret = $state(0)
  let active = $state(0)
  let hidden = $state('')
  const word = $derived(/(?:^|\s)([#@+/][^\s#@+/]*)$/.exec(text.slice(0, caret))?.[1] ?? '')
  const suggestions = $derived.by(() => {
    if (!word || word === hidden) return []
    const names = {
      '#': () => (defaults.parent_id ? [] : activeProjects().map(({ name }) => name)),
      '@': allLabels,
      '+': () => membersOf(location.project_id).map(({ name }) => name),
      '/': () => (defaults.parent_id ? [] : sectionsOf(location.project_id).map(({ name }) => name)),
    }[word[0]]!()
    const query = word.slice(1).toLowerCase()
    return names.filter((name) => name.toLowerCase().includes(query) && name.toLowerCase() !== query).slice(0, 7)
  })
  $effect(() => {
    void word
    active = 0
  })

  function accept(name: string) {
    const before = `${text.slice(0, caret - word.length)}${word[0]}${name} `
    text = before + text.slice(caret)
    hidden = ''
    // Right away, or the caret would jump while typing on.
    flushSync()
    input.focus()
    input.setSelectionRange(before.length, before.length)
    caret = before.length
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return
    if (suggestions.length) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        active = (active + (event.key === 'ArrowDown' ? 1 : -1) + suggestions.length) % suggestions.length
        event.preventDefault()
        return
      }
      if (event.key === 'Enter' || event.key === 'Tab') {
        accept(suggestions[active])
        event.preventDefault()
        return
      }
      if (event.key === 'Escape') {
        hidden = word
        event.preventDefault()
        event.stopPropagation()
        return
      }
    }
    if (event.key === 'Enter') {
      event.preventDefault()
      submit()
    }
  }

  const track = () => (caret = input.selectionStart)
</script>

<form class="editor" onsubmit={(event) => { event.preventDefault(); submit() }}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" onkeydown={(event) => {
    if (event.key === 'Escape' && !event.defaultPrevented) { event.preventDefault(); onclose() }
  }}>
    <textarea class="name" rows="1" data-autofocus bind:this={input} bind:value={text} {onkeydown} oninput={track} onkeyup={track} onclick={track}
      placeholder={defaults.parent_id ? 'Subtask' : 'Task, “Water plants every Sunday @home p2”'} aria-label="Task name"
      {@attach (element) => element.focus()}></textarea>
    {#if suggestions.length}
      <div class="menu suggestions" role="listbox">
        {#each suggestions as name, i (name)}
          <button type="button" role="option" aria-selected={i === active} class={{ active: i === active }}
            onmousedown={(event) => { event.preventDefault(); accept(name) }}>
            <span class="muted">{word[0]}</span>{name}
          </button>
        {/each}
      </div>
    {/if}
    {#if parsed.matches.length}
      <div class="matches">
        {#each parsed.matches as match (match.start)}
          <button type="button" title="Keep as plain text" onclick={() => { ignored.push(match.text.toLowerCase()); input.focus() }}>
            {match.text}<Icon name="close" size={11} />
          </button>
        {/each}
      </div>
    {/if}
    <textarea class="description" rows="1" bind:value={description} placeholder="Description" aria-label="Description"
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
          <span>{where?.name}{section ? ` / ${section.name}` : ''}</span><Icon name="down" size={13} />
        {/snippet}
        {#snippet children(close)}
          <ProjectMenu projectId={location.project_id} sectionId={location.section_id}
            onpick={(project_id, section_id) => { picked.location = { project_id, section_id }; close() }} />
        {/snippet}
      </Popover>
    {/if}
    <span class="grow"></span>
    <button type="button" class="btn" onclick={onclose}>Close</button>
    <button class="btn primary" disabled={!parsed.content || saving}>Add</button>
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
  .suggestions { position: absolute; z-index: 5; top: 38px; left: 8px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; box-shadow: var(--shadow); font-size: 14px; }
  .suggestions button { gap: 3px; }
  .matches { display: flex; flex-wrap: wrap; gap: 4px; margin: 5px 0; }
  .matches button { display: inline-flex; align-items: center; gap: 4px; padding: 1px 6px; border-radius: 5px; background: var(--accent-soft); color: var(--accent); font-size: 12.5px; }
  .pills { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
  footer { display: flex; align-items: center; gap: 8px; padding: 9px 12px; border-top: 1px solid var(--line); }
</style>
