<script lang="ts">
  // Pick a template, and add what is in it.
  import { nameOf } from '../lib/prose'
  import { untrack } from 'svelte'
  import { formatDate, formatTime } from '../lib/dates'
  import { fold } from '../lib/fold'
  import { route } from '../lib/router.svelte'
  import { activeProjects, inbox, store } from '../lib/store.svelte'
  import { applyTemplate, editTemplate, findTemplate } from '../lib/template-actions.svelte'
  import { EXAMPLES, dateOf, describe, firstDay, hasDates } from '../lib/templates'
  import { color } from '../lib/theme.svelte'
  import type { Template } from '../lib/types'
  import Days from './Days.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  type Choice = Pick<Template, 'name' | 'data'> & { id?: string }
  let { template, into, onclose }: { template?: Choice; /** The project to add it to. */ into?: string; onclose: () => void } = $props()

  let search = $state('')
  const found = (list: readonly Choice[]) => {
    const words = fold(search).split(/\s+/).filter(Boolean)
    // Also by what is in it.
    return list.filter(({ name, data }) => {
      const text = fold([name, ...data.tasks.map(({ content }) => content)].join(' '))
      return words.every((word) => text.includes(word))
    })
  }
  const own = $derived(found(store.templates))
  const examples = $derived(found(EXAMPLES))

  let chosen = $state.raw<Choice>()
  let name = $state('')
  /** The project to add it to, or empty for a new one. */
  let to = $state('')
  let day = $state('')
  function choose(choice: Choice) {
    chosen = choice
    name = choice.name
    // A single task usually goes where the user is.
    const here = route.path.match(/^\/project\/([^/]+)$/)?.[1]
    to = into ?? (choice.data.kind === 'project' ? '' : activeProjects().some(({ id }) => id === here) ? here! : inbox().id)
    day = firstDay(choice.data, store.today)
  }
  untrack(() => template && choose(template))

  const early = $derived(day && chosen ? chosen.data.tasks.filter((task) => (dateOf(task, day) ?? store.today) < store.today).length : 0)
  const level = (index: number): number => {
    const parent = chosen!.data.tasks[index]?.parent
    return parent === undefined ? 0 : 1 + level(parent)
  }
  /** By section, those without first. */
  const groups = $derived.by(() => {
    if (!chosen) return []
    const { sections, tasks } = chosen.data
    const sectionOf = (index: number): number => (tasks[index].parent === undefined ? (tasks[index].section ?? -1) : sectionOf(tasks[index].parent!))
    const items = tasks.map((task, i) => ({ task, level: level(i), section: sectionOf(i), date: day ? dateOf(task, day) : null }))
    return ['', ...sections].map((title, i) => ({ title, items: items.filter(({ section }) => section === i - 1) })).filter(({ title, items }) => title || items.length)
  })

  const current = $derived(findTemplate(chosen?.id))

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!chosen || (!to && !name.trim())) return
    const { data, id } = chosen
    onclose()
    applyTemplate(data, { to: to ? { project_id: to } : { name: name.trim() }, day: day || store.today, template: id })
  }
</script>

{#snippet choices(list: readonly Choice[])}
  <ul class="menu">
    {#each list as choice (choice)}
      <li><button type="button" onclick={() => choose(choice)}>
        <span class="dot" style:background={color(choice.data.color)}></span><span class="grow truncate">{choice.name}</span><span class="small muted">{describe(choice.data)}</span>
      </button></li>
    {/each}
  </ul>
{/snippet}

{#if !chosen}
  <Modal title="Use a template" {onclose} width={440}>
    <div class="pick">
      <form class="find" onsubmit={(event) => { event.preventDefault(); const first = own[0] ?? examples[0]; if (first) choose(first) }}>
        <input class="field" type="search" data-autofocus placeholder="Find a template" aria-label="Find a template" bind:value={search} />
      </form>
      {#if store.templates.length}{@render choices(own)}{:else if !search}<p class="muted">Save a project as a template from its menu, and it shows up here.</p>{/if}
      {#if examples.length}<h3 class="small muted">Examples</h3>{@render choices(examples)}{/if}
      {#if !own.length && !examples.length}<p class="muted">Nothing found</p>{/if}
      {#if store.templates.length}<p class="small manage"><a href="/settings/templates" onclick={onclose}>Edit and manage templates</a></p>{/if}
    </div>
  </Modal>
{:else}
  <Modal title={chosen.name} {onclose} width={440}>
    <form onsubmit={submit}>
      <label class="stack">Add to
        <select class="field" bind:value={to}>
          <option value="">A new project</option>
          {#each activeProjects() as { id, name } (id)}<option value={id}>{name}</option>{/each}
        </select>
      </label>
      {#if !to}<label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={name} /></label>{/if}
      {#if hasDates(chosen.data)}
        <div class="when" role="group" aria-labelledby="when">
          <strong id="when">When is it?</strong>
          <Days compact value={day} onpick={(date) => (day = date)} />
          <p class="small muted">The dates below are counted from this day.</p>
        </div>
        {#if early}<p class="small warn" role="status">{early === 1 ? 'One task is' : `${early} tasks are`} due before today with this day.</p>{/if}
      {/if}
      <div class="preview small" role="group" aria-label="What is in it" tabindex="-1">
        {#each groups as { title, items }, i (i)}
          {#if title}<strong>{title}</strong>{/if}
          <ul>
            {#each items as { task, level, date }, i (i)}
              <li style:padding-left="{level * 16}px">
                <span class="circle"></span><span class="grow truncate">{nameOf(task)}</span>
                {#if date}<span class={['muted date', { warn: date < store.today }]}>{#if task.recurrence}<Icon name="repeat" size={12} />{/if}{formatDate(date, store.today)}{task.due_time ? ` ${formatTime(task.due_time)}` : ''}</span>{/if}
              </li>
            {/each}
          </ul>
        {/each}
      </div>
      <div class="row end">
      <button class="btn primary">{to ? `Add ${chosen.data.tasks.length === 1 ? 'task' : `${chosen.data.tasks.length} tasks`}` : 'Create project'}</button>
      {#if current}<button type="button" class="btn" onclick={() => { onclose(); editTemplate(current, day || firstDay(current.data, store.today)) }}>Edit template</button>{/if}
      </div>
    </form>
  </Modal>
{/if}

<style>
  .pick { padding: 4px 9px 14px; }
  .pick p { padding: 4px 9px; }
  .pick .manage { margin-top: 6px; }
  h3 { margin: 10px 9px 2px; font-weight: 600; }
  .menu { padding: 0; }
  .menu button { gap: 10px; }
  form:not(.find) { display: grid; gap: 16px; padding: 10px 18px 18px; }
  .find { padding: 4px 9px 8px; }
  .find .field { width: 100%; }
  form > * { min-width: 0; }
  /* Always in reach, also when the rest doesn't fit. */
  .end { position: sticky; bottom: 0; z-index: 1; margin: -10px -18px -18px; padding: 10px 18px 18px; background: var(--bg-dialog); }
  .row .primary { flex: 1; justify-content: center; }
  .field { height: 40px; }
  .when { display: grid; gap: 8px; }
  .when strong { font-size: 14px; font-weight: 600; }
  .warn { color: var(--soon); }
  p.warn { margin-top: -10px; }
  .preview { max-height: 232px; overflow-y: auto; border: 1px solid var(--line); border-radius: 10px; padding: 8px 12px; }
  .preview ul + strong { display: block; margin-top: 8px; }
  .preview li { display: flex; align-items: center; gap: 8px; padding-block: 3px; }
  .circle { width: 11px; height: 11px; flex: none; border: 1.5px solid var(--p4); border-radius: 50%; }
  .date { display: flex; align-items: center; gap: 4px; flex: none; }
</style>
