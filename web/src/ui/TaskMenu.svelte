<script lang="ts">
  import { resumeKeys } from '../lib/keys'
  import { completeForever, deleteTasks, duplicateTask, moveTasks, relabelTasks, setTurns, skipTurn, updateTasks, type TaskInput } from '../lib/actions'
  import { nextTurn } from '../lib/chores'
  import { addDays, format, weekday } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import { clearSelection, targetsOf } from '../lib/selection.svelte'
  import { isShared, isWaiting, membersOf, store } from '../lib/store.svelte'
  import { uses } from '../lib/settings.svelte'
  import { PRIORITY_NAMES, priorityColor } from '../lib/theme.svelte'
  import { toast } from '../lib/toasts.svelte'
  import type { Task } from '../lib/types'
  import Icon from './Icon.svelte'
  import LabelMenu from './LabelMenu.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import ProjectMenu from './ProjectMenu.svelte'
  import TurnsMenu from './TurnsMenu.svelte'
  import WaitMenu from './WaitMenu.svelte'

  interface Props {
    task: Task
    close: () => void
    /** Add another right above it, in lists with an order of their own. */
    onabove?: () => void
  }
  let { task, close, onabove }: Props = $props()

  let moving = $state(false)
  let waiting = $state(false)
  let assigning = $state(false)
  let labeling = $state(false)
  const targets = $derived(targetsOf(task))
  const several = $derived(targets.length > 1)
  /** People can only be chosen for one project at a time. */
  const assignable = $derived(isShared(task.project_id) && targets.every(({ project_id }) => project_id === task.project_id))
  const next = $derived(nextTurn(task, membersOf(task.project_id)))
  const { today } = store
  const dates = [
    ['Today', today, 'today'],
    ['Tomorrow', addDays(today, 1), 'tomorrow'],
    ['Next week', addDays(today, 7 - weekday(today)), 'week'],
  ] as const

  function run(action: (tasks: Task[]) => void) {
    const tasks = targets
    close()
    action(tasks)
    clearSelection()
    void resumeKeys()
  }
  /** What all of them have. */
  const labels = $derived(targets[0]?.labels.filter((label) => targets.every((task) => task.labels.includes(label))) ?? [])
  const update = (input: TaskInput, done?: string) =>
    run((tasks) => updateTasks(tasks, () => input, tasks.length > 1 || input.due_date ? done : undefined))
  function duplicate() {
    const copy = duplicateTask(task)
    toast('Task duplicated', { action: { label: 'Open', run: () => openTask(copy.id) } })
  }
</script>

{#if moving}
  <ProjectMenu projectId={task.project_id} sectionId={task.section_id}
    onpick={(project_id, section_id) => run((tasks) => moveTasks(tasks, project_id, section_id))} />
{:else if assigning}
  {#if several}<PersonMenu projectId={task.project_id} value={null} onpick={(assignee_id) => update({ assignee_id }, 'assigned')} />
  {:else}
    <TurnsMenu {task} onpick={(assignee_id) => update({ assignee_id })} onturns={(turns, repeat) => run(() => setTurns(task, turns, repeat))} onskip={() => run(() => skipTurn(task))} {close} />
  {/if}
{:else if labeling}
  <LabelMenu value={labels} onchange={(next) => relabelTasks(targets, labels, next)} />
{:else if waiting}
  <WaitMenu tasks={targets} close={() => { close(); clearSelection(); void resumeKeys() }} />
{:else}
  <div class="menu">
    {#if several}
      <p class="small muted count">{targets.length} selected tasks</p>
    {:else}
      <button type="button" onclick={() => run(() => openTask(task.id))}><Icon name="edit" size={16} />Open</button>
    {/if}
    <hr />
    <div class="choices" role="group" aria-label="Date">
      {#each dates as [name, date, icon]}
        <button type="button" class={{ active: !several && task.due_date === date }} aria-pressed={!several && task.due_date === date} onclick={() => update({ due_date: date }, 'rescheduled')}>
          <Icon name={icon} />{name}<span class="muted">{format(date, { weekday: 'short', day: 'numeric' })}</span>
        </button>
      {/each}
    </div>
    <div class="choices" role="group" aria-label="Priority">
      {#each [1, 2, 3, 4] as priority}
        <button type="button" class={{ active: !several && task.priority === priority }} aria-pressed={!several && task.priority === priority} title="{PRIORITY_NAMES[priority]} ({priority})" aria-label="Priority {PRIORITY_NAMES[priority]}"
          style:color={priorityColor(priority)} onclick={() => update({ priority }, 'changed')}><Icon name="flag" size={18} fill={priority < 4} /></button>
      {/each}
    </div>
    <hr />
    {#if !several && task.recurrence}<button type="button" title="It won’t repeat after this" onclick={() => run(() => completeForever(task))}><Icon name="done" size={16} />Complete for good</button>{/if}
    {#if !several && next && task.assignee_id}
      <button type="button" onclick={() => run(() => skipTurn(task))}><Icon name="right" size={16} /><span class="truncate">{task.assignee_id === store.user?.id ? 'Skip my turn' : 'Skip this turn'}</span><span class="end small then truncate">then {next.name}</span></button>
    {/if}
    {#if assignable}<button type="button" onclick={() => (assigning = true)}><Icon name="user" size={16} />{several || !(next || uses('chores')) ? 'Assign to…' : 'Assign or take turns…'}</button>{/if}
    {#if uses('waiting') || targets.some(isWaiting)}<button type="button" onclick={() => (waiting = true)}><Icon name="wait" size={16} />Wait until…</button>{/if}
    <button type="button" onclick={() => (moving = true)}><Icon name="move" size={16} />Move to…</button>
    {#if several}<button type="button" onclick={() => (labeling = true)}><Icon name="label" size={16} />Labels…</button>{/if}
    {#if !several && onabove}<button type="button" onclick={() => { close(); onabove() }}><Icon name="plus" size={16} />Add task above</button>{/if}
    {#if !several}<button type="button" onclick={() => run(duplicate)}><Icon name="copy" size={16} />Duplicate</button>{/if}
    <hr />
    <button type="button" class="danger" onclick={() => run(deleteTasks)}><Icon name="trash" size={16} />Delete</button>
  </div>
{/if}

<style>
  .menu { width: 252px; }
  .menu .then { color: var(--muted); }
  .count { padding: 6px 9px 4px; }
  .choices { display: flex; gap: 3px; padding: 2px 0; }
  .choices button { flex: 1; display: grid; justify-items: center; gap: 0; padding: 6px 4px; font-size: 13px; }
  .choices .muted { font-size: 11.5px; }
</style>
