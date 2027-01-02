<script lang="ts">
  import { nameOf } from '../lib/prose'
  import { go, openTask } from '../lib/router.svelte'
  import { activeProjects, allLabels, byDate, isWaiting, openTasks, project, sorted, store, waitingTasks } from '../lib/store.svelte'
  import { isFlexible } from '../lib/chores'
  import { formatSchedule } from '../lib/dates'
  import { uses } from '../lib/settings.svelte'
  import { fold, startsWords } from '../lib/fold'
  import { ADMIN_TABS, SECTIONS, showHeading, TABS } from '../lib/tabs'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { EXAMPLES } from '../lib/templates'
  import { PRIORITY_NAMES, chooseTheme, color, priorityColor } from '../lib/theme.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import Modal from './Modal.svelte'

  interface Props {
    onclose: () => void
    onadd: (text: string) => void
    onhelp: () => void
    onproject: () => void
    onnotices: () => void
  }
  let { onclose, onadd, onhelp, onproject, onnotices }: Props = $props()

  interface Result {
    key: string
    icon: IconName
    name: string
    /** Of the first ones, a heading above those that belong together. */
    group?: string
    hint?: string
    color?: string
    /** Of a task, which looks like it does elsewhere. */
    priority?: number
    /** Other words to find it by, for those that aren't found by name. */
    words?: string
    /** Changes what is shown here, instead of going somewhere. */
    stays?: boolean
    run: () => void
  }

  let query = $state('')
  let active = $state(0)
  /** How many tasks to show. */
  let most = $state(40)

  const pages: [string, string, IconName][] = [
    ['Inbox', '/inbox', 'inbox'], ['Today', '/today', 'today'], ['Upcoming', '/upcoming', 'upcoming'], ...(uses('plan') ? [['Plan my day', '/plan', 'sun'] as [string, string, IconName]] : []),
    ['Assigned to me', '/assigned', 'user'], ...(uses('waiting') || waitingTasks().length ? [['Waiting', '/waiting', 'wait'] as [string, string, IconName]] : []), ['Completed', '/completed', 'done'], ...(uses('statistics') ? [['Statistics', '/statistics', 'chart'] as [string, string, IconName]] : []), ['Activity', '/activity', 'clock'], ['Trash', '/trash', 'trash'], ['Settings', '/settings', 'settings'],
  ]
  /** Things to do. These are below the tasks, as those have such words too. */
  const actions: Result[] = [
    { key: 'notices', icon: 'bell', name: 'Notifications', get hint() { return store.unread?.length ? `${store.unread.length > 99 ? '99+' : store.unread.length} unread` : undefined }, words: 'bell unread messages alerts news', run: () => onnotices() },
    { key: 'project', icon: 'plus', name: 'New project', words: 'create list add', run: () => onproject() },
    { key: 'help', icon: 'help', name: 'Tips and shortcuts', words: 'help keyboard keys how to', run: () => onhelp() },
    ...(uses('templates') ? [{ key: 'template', icon: 'template' as const, name: 'Add from a template', words: 'use create', run: () => void (templateDialog.open = { use: true }) }] : []),
    ...([['dark', 'Dark theme'], ['light', 'Light theme'], ['system', 'Automatic theme']] as const).map(([value, name]) => ({
      key: `theme ${value}`, icon: 'palette' as const, name, words: 'mode appearance night day', run: () => chooseTheme(value),
    })),
    ...SECTIONS.map(({ path, heading, title, words }) => ({ key: `section ${title}`, icon: 'settings' as const, name: title, hint: 'Settings', words, run: () => { go(path); showHeading(heading) } })),
  ]
  /** What to look in, prepared once as it takes long for thousands of tasks. */
  const texts = $derived(openTasks().map((task) => ({ task, text: fold(`${nameOf(task)} ${task.description} ${task.labels.map((label) => `@${label}`).join(' ')}`) })))
  const results = $derived.by<Result[]>(() => {
    const words = fold(query).split(/[\s/]+/).filter(Boolean)
    const matches = (text: string) => {
      const folded = fold(text)
      return words.every((word) => folded.includes(word))
    }
    const starts = (text: string) => startsWords(fold(text), words)
    /** Found by name, with those where a word starts with it first. */
    const named = (all: Result[]) => all.filter(({ name }) => matches(name)).sort((a, b) => Number(starts(b.name)) - Number(starts(a.name)))
    const places: Result[] = [
      ...pages.map(([name, path, icon]) => ({ key: path, icon, name, group: 'Go to', run: () => go(path) })),
      ...activeProjects().filter((project) => !project.is_inbox).map((project) => ({
        key: project.id, icon: 'list' as const, name: project.name, group: 'Projects', color: color(project.color), run: () => go(`/project/${project.id}`),
      })),
      ...allLabels().map((label) => ({ key: `@${label}`, icon: 'label' as const, name: `@${label}`, run: () => go(`/label/${encodeURIComponent(label)}`) })),
      ...(uses('templates') ? [...store.templates, ...EXAMPLES] : []).map((template, i) => ({
        key: `template ${i}`, icon: 'template' as const, name: template.name, hint: i < store.templates.length ? 'Use template' : 'Use example', words: 'templates',
        run: () => void (templateDialog.open = { use: true, template }),
      })),
      ...TABS.filter(({ feature }) => !feature || uses(feature)).map(({ path, title, words }) => ({
        key: `tab ${path}`, icon: path.endsWith('templates') ? ('template' as const) : ('settings' as const), name: title, hint: 'Settings', words, run: () => go(path),
      })),
      ...(store.user?.is_admin ? ADMIN_TABS.map(({ path, title, words }) => ({ key: path, icon: 'shield' as const, name: title, hint: 'Administration', words, run: () => go(path) })) : []),
    ]
    if (!words.length) return places.filter(({ group }) => group).concat(actions.filter(({ key }) => ['notices', 'project', 'help', 'template'].includes(key)).map((action) => ({ ...action, group: 'More' })))
    const archived = store.projects.filter((project) => project.archived).map((project): Result => ({
      key: project.id, icon: 'list', name: project.name, hint: 'Archived', color: color(project.color), run: () => go(`/project/${project.id}`),
    }))
    const found = texts.filter(({ text }) => words.every((word) => text.includes(word))).map(({ task }) => task)
    const tasks = sorted(found, byDate).map((task) => ({
      key: task.id, icon: 'done' as const, priority: task.priority, name: nameOf(task), run: () => openTask(task.id),
      // Only looked up for those that are shown.
      get hint() { return [isWaiting(task) && 'Waiting', !isFlexible(task) && formatSchedule(task, store.today), project(task.project_id)?.name].filter(Boolean).join(' · ') },
    }))
    const text = query.trim()
    // Those with another word for it come after the tasks, or typing a common
    // word would show settings first. So do those with it in the middle of a word.
    const others = [...actions, ...archived]
    const inOrder = named(tasks).concat(tasks.filter(({ name }) => !matches(name)))
    return places.filter(({ name }) => starts(name)).slice(0, 8).concat(
      inOrder.slice(0, most),
      inOrder.length > most ? [{ key: 'more', icon: 'down', name: `${inOrder.length - most} more tasks`, stays: true, run: () => (most += 200) }] : [],
      named([...others, ...places.filter(({ name }) => !starts(name))]).slice(0, 8),
      [...others, ...places].filter(({ name, hint = '', words = '' }) => !matches(name) && starts(`${hint} ${name} ${words}`)).slice(0, 8),
      { key: 'add', icon: 'plus', name: `Add task “${text}”`, run: () => onadd(text) },
      { key: 'completed', icon: 'search', name: `Find “${text}” in completed tasks`, run: () => go(`/completed?find=${encodeURIComponent(text)}`) },
    )
  })
  $effect(() => {
    void query
    active = 0
    most = 40
  })

  function run(result?: Result) {
    if (!result) return
    if (!result.stays) onclose()
    result.run()
  }
  function onkeydown(event: KeyboardEvent) {
    // Enter and the arrows are for picking characters then, such as in Japanese.
    if (event.isComposing) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      active = (active + (event.key === 'ArrowDown' ? 1 : -1) + results.length) % results.length
      document.getElementById(`result-${active}`)?.scrollIntoView({ block: 'nearest' })
    } else if (event.key === 'Enter') {
      event.preventDefault()
      run(results[active])
    }
  }
</script>

<Modal title="Search" bare width={560} {onclose}>
  <div class="search row">
    <Icon name="search" />
    <input data-autofocus enterkeyhint="go" placeholder="Find tasks, projects, settings and more" aria-label="Search" role="combobox" aria-expanded="true" aria-autocomplete="list" aria-controls="results" aria-activedescendant="result-{active}" bind:value={query} {onkeydown} />
  </div>
  <div class="menu results" id="results" role="listbox" aria-label="Results">
    {#each results as result, i (result.key)}
      {#if !query.trim() && result.group && result.group !== results[i - 1]?.group}<p class="group" role="presentation">{result.group}</p>{/if}
      <button type="button" role="option" aria-selected={i === active} tabindex="-1" id="result-{i}" class={{ active: i === active }} onclick={() => run(result)} onmousemove={() => (active = i)}>
        {#if result.priority}<span class="circle" style:--color={priorityColor(result.priority)}></span>{#if result.priority < 4}<span class="visually-hidden">Priority: {PRIORITY_NAMES[result.priority]}.</span>{/if}{:else if result.color}<span class="dot" style:background={result.color}></span>{:else}<Icon name={result.icon} size={16} />{/if}
        <span class="grow words"><span class="truncate">{result.name}</span><span class="small muted truncate hint">{result.hint}</span></span>
      </button>
    {/each}
  </div>
</Modal>

<style>
  .search { padding: 13px 16px; border-bottom: 1px solid var(--line); }
  input { flex: 1; min-width: 0; border: 0; outline: 0; background: none; font-size: 16px; }
  .results { max-height: 50vh; overflow: auto; }
  .group { padding: 10px 10px 4px; color: var(--muted); font-size: 12.5px; font-weight: 600; }
  /* At the bottom of the screen, so the text field would move with every result. */
  @media (max-width: 760px) { .results { height: 75vh; height: calc(80dvh - var(--keyboard, 0px)); max-height: none; } }
  .words { display: flex; align-items: baseline; gap: 10px; min-width: 0; }
  .words > :first-child { flex: 1; }
  .hint { flex: none; max-width: 45%; }
  /* Below it, as the word that was searched for could fall off otherwise. */
  @media (max-width: 760px) { .words { display: block; } .words > span { display: block; max-width: none; } }
  .results .dot { margin: 3px; }
  .circle { flex: none; width: 14px; height: 14px; margin: 1px; border: 1.5px solid var(--color); border-radius: 50%; }
</style>
