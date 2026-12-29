<script lang="ts">
  import { go, openTask } from '../lib/router.svelte'
  import { activeProjects, allLabels, byDate, isWaiting, openTasks, project, store } from '../lib/store.svelte'
  import { ADMIN_TABS, TABS } from '../lib/tabs'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { EXAMPLES } from '../lib/templates'
  import { color, priorityColor } from '../lib/theme.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import Modal from './Modal.svelte'

  let { onclose, onadd }: { onclose: () => void; onadd: (text: string) => void } = $props()

  interface Result {
    key: string
    icon: IconName
    name: string
    hint?: string
    color?: string
    /** Of a task, which looks like it does elsewhere. */
    priority?: number
    /** Other words to find it by, for those that aren't found by name. */
    words?: string
    run: () => void
  }

  let query = $state('')
  let active = $state(0)

  const pages: [string, string, IconName][] = [
    ['Inbox', '/inbox', 'inbox'], ['Today', '/today', 'today'], ['Upcoming', '/upcoming', 'upcoming'], ['Plan my day', '/plan', 'sun'],
    ['Assigned to me', '/assigned', 'user'], ['Waiting', '/waiting', 'wait'], ['Completed', '/completed', 'done'], ['Statistics', '/statistics', 'chart'], ['Activity', '/activity', 'clock'], ['Trash', '/trash', 'trash'], ['Settings', '/settings', 'settings'],
  ]
  const results = $derived.by<Result[]>(() => {
    const words = query.toLowerCase().split(/[\s/]+/).filter(Boolean)
    const matches = (text: string) => words.every((word) => text.toLowerCase().includes(word))
    const places: Result[] = [
      ...pages.map(([name, path, icon]) => ({ key: path, icon, name, run: () => go(path) })),
      ...activeProjects().filter((project) => !project.is_inbox).map((project) => ({
        key: project.id, icon: 'list' as const, name: project.name, color: color(project.color), run: () => go(`/project/${project.id}`),
      })),
      ...allLabels().map((label) => ({ key: `@${label}`, icon: 'label' as const, name: `@${label}`, run: () => go(`/label/${encodeURIComponent(label)}`) })),
      ...[...store.templates, ...EXAMPLES].map((template, i) => ({
        key: `template ${i}`, icon: 'template' as const, name: template.name, hint: i < store.templates.length ? 'Use template' : 'Use example', words: 'templates',
        run: () => void (templateDialog.open = { use: true, template }),
      })),
      ...TABS.map(({ path, title, words }) => ({
        key: `tab ${path}`, icon: path.endsWith('templates') ? ('template' as const) : ('settings' as const), name: title, hint: 'Settings', words, run: () => go(path),
      })),
      ...(store.user?.is_admin ? ADMIN_TABS.map(({ path, title, words }) => ({ key: path, icon: 'shield' as const, name: title, hint: 'Administration', words, run: () => go(path) })) : []),
    ]
    if (!words.length) return places.slice(0, 12)
    const tasks = openTasks()
      .filter((task) => matches(`${task.content} ${task.description} ${task.labels.map((label) => `@${label}`).join(' ')}`))
      .sort(byDate)
      .map((task) => ({ key: task.id, icon: 'done' as const, priority: task.priority, name: task.content, hint: `${isWaiting(task) ? 'Waiting · ' : ''}${project(task.project_id)?.name}`, run: () => openTask(task.id) }))
    const text = query.trim()
    // Those with another word for it come after the tasks, or typing a common
    // word would show settings first.
    return places.filter(({ name }) => matches(name)).slice(0, 8).concat(
      tasks.filter(({ name }) => matches(name)).concat(tasks.filter(({ name }) => !matches(name))).slice(0, 40),
      places.filter(({ name, hint = '', words = '' }) => !matches(name) && matches(`${hint} ${name} ${words}`)).slice(0, 8),
      { key: 'add', icon: 'plus', name: `Add task “${text}”`, run: () => onadd(text) },
    )
  })
  $effect(() => {
    void query
    active = 0
  })

  function run(result?: Result) {
    if (!result) return
    onclose()
    result.run()
  }
  function onkeydown(event: KeyboardEvent) {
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
    <input data-autofocus placeholder="Search tasks, projects and labels" aria-label="Search" role="combobox" aria-expanded="true" aria-autocomplete="list" aria-controls="results" aria-activedescendant="result-{active}" bind:value={query} {onkeydown} />
  </div>
  <div class="menu results" id="results" role="listbox" aria-label="Results">
    {#each results as result, i (result.key)}
      <button type="button" role="option" aria-selected={i === active} tabindex="-1" id="result-{i}" class={{ active: i === active }} onclick={() => run(result)} onmousemove={() => (active = i)}>
        {#if result.priority}<span class="circle" style:--color={priorityColor(result.priority)}></span>{:else if result.color}<span class="dot" style:background={result.color}></span>{:else}<Icon name={result.icon} size={16} />{/if}
        <span class="grow truncate">{result.name}</span><span class="small muted">{result.hint}</span>
      </button>
    {/each}
  </div>
</Modal>

<style>
  .search { padding: 13px 16px; border-bottom: 1px solid var(--line); }
  input { flex: 1; min-width: 0; border: 0; outline: 0; background: none; font-size: 16px; }
  .results { max-height: 50vh; overflow: auto; }
  .results .dot { margin: 3px; }
  .circle { flex: none; width: 14px; height: 14px; margin: 1px; border: 1.5px solid var(--color); border-radius: 50%; }
</style>
