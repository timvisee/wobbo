<script lang="ts">
  import { addTask, deleteTask, updateTask } from '../lib/actions'
  import { addDays, format, weekday } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import { store } from '../lib/store.svelte'
  import { PRIORITY_NAMES, priorityColor } from '../lib/theme.svelte'
  import { toast } from '../lib/toasts.svelte'
  import type { Task } from '../lib/types'
  import Icon from './Icon.svelte'
  import ProjectMenu from './ProjectMenu.svelte'

  let { task, close }: { task: Task; close: () => void } = $props()

  let moving = $state(false)
  const { today } = store
  const dates = [
    ['Today', today, 'today'],
    ['Tomorrow', addDays(today, 1), 'tomorrow'],
    ['Next week', addDays(today, 7 - weekday(today)), 'week'],
  ] as const

  function run(action: () => void) {
    close()
    action()
  }
  function duplicate() {
    const { content, description, priority, project_id, section_id, parent_id, due_date, due_time, recurrence, assignee_id, labels } = $state.snapshot(task)
    addTask({ content, description, priority, project_id, section_id, parent_id, due_date, due_time, recurrence, assignee_id, labels })
    toast('Task duplicated')
  }
</script>

{#if moving}
  <ProjectMenu projectId={task.project_id} sectionId={task.section_id}
    onpick={(project_id, section_id) => run(() => updateTask(task, { project_id, section_id }))} />
{:else}
  <div class="menu">
    <button type="button" onclick={() => run(() => openTask(task.id))}><Icon name="edit" size={16} />Open</button>
    <hr />
    <div class="choices" role="group" aria-label="Date">
      {#each dates as [name, date, icon]}
        <button type="button" class={{ active: task.due_date === date }} onclick={() => run(() => updateTask(task, { due_date: date }))}>
          <Icon name={icon} />{name}<span class="muted">{format(date, { weekday: 'short', day: 'numeric' })}</span>
        </button>
      {/each}
    </div>
    <div class="choices" role="group" aria-label="Priority">
      {#each [1, 2, 3, 4] as priority}
        <button type="button" class={{ active: task.priority === priority }} title="{PRIORITY_NAMES[priority]} ({priority})" aria-label="Priority {PRIORITY_NAMES[priority]}"
          style:color={priorityColor(priority)} onclick={() => run(() => updateTask(task, { priority }))}><Icon name="flag" size={18} fill={priority < 4} /></button>
      {/each}
    </div>
    <hr />
    <button type="button" onclick={() => (moving = true)}><Icon name="move" size={16} />Move to…</button>
    <button type="button" onclick={() => run(duplicate)}><Icon name="copy" size={16} />Duplicate</button>
    <hr />
    <button type="button" class="danger" onclick={() => run(() => deleteTask(task))}><Icon name="trash" size={16} />Delete</button>
  </div>
{/if}

<style>
  .menu { width: 252px; }
  .choices { display: flex; gap: 3px; padding: 2px 0; }
  .choices button { flex: 1; display: grid; justify-items: center; gap: 0; padding: 6px 4px; font-size: 13px; }
  .choices .muted { font-size: 11.5px; }
</style>
