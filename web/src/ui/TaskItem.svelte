<script lang="ts">
  import { describeRule, formatSchedule } from '../lib/dates'
  import { openTask } from '../lib/router.svelte'
  import { completeTask, deleteTask, reopenTask, updateTask } from '../lib/actions'
  import { person, project, schedule, store, subtasksOf } from '../lib/store.svelte'
  import { color, priorityColor } from '../lib/theme.svelte'
  import type { Task } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import DatePicker from './DatePicker.svelte'
  import Icon from './Icon.svelte'
  import Popover from './Popover.svelte'
  import PriorityMenu from './PriorityMenu.svelte'
  import Self from './TaskItem.svelte'

  interface Props {
    task: Task
    /** Mention the project, in lists that mix projects. */
    showProject?: boolean
    /** Leave out the date, in lists for a single day. */
    hideDate?: boolean
    card?: boolean
  }
  let { task, showProject = false, hideDate = false, card = false }: Props = $props()

  const done = $derived(task.completed_at !== null)
  const children = $derived(task.parent_id ? [] : subtasksOf(task.id))
  const assignee = $derived(task.assignee_id ? person(task.project_id, task.assignee_id) : undefined)
  const where = $derived(project(task.project_id))
  const due = $derived.by(() => {
    if (!task.due_date) return ''
    if (hideDate) return task.due_time ? formatSchedule(task, task.due_date).replace('Today ', '') : ''
    return formatSchedule(task, store.today)
  })
  const urgency = $derived(
    !task.due_date || done ? '' : task.due_date < store.today ? 'overdue' : task.due_date === store.today ? 'today' : 'soon',
  )
</script>

<div class={['task', { card, done }]}>
  <button type="button" class={['check', { important: task.priority < 4 }]} style:--color={priorityColor(task.priority)}
    aria-label={done ? `Reopen ${task.content}` : `Complete ${task.content}`}
    onclick={() => (done ? reopenTask(task) : completeTask(task))}>
    <Icon name="check" size={13} />
  </button>
  <button type="button" class="main" onclick={() => openTask(task.id)}>
    <span class="content">{task.content}</span>
    {#if task.description}<span class="description truncate">{task.description.split('\n')[0]}</span>{/if}
    {#if due || (task.recurrence && hideDate) || children.length || task.comment_count || task.labels.length || showProject}
      <span class="meta">
        {#if due || task.recurrence}
          <span class={urgency} title={task.recurrence ? describeRule(task.recurrence) : undefined}>
            {#if !hideDate}<Icon name="calendar" size={13} />{/if}{due}{#if task.recurrence}<Icon name="repeat" size={13} />{/if}
          </span>
        {/if}
        {#if children.length}
          <span><Icon name="subtasks" size={13} />{children.filter((child) => child.completed_at).length}/{children.length}</span>
        {/if}
        {#if task.comment_count}<span><Icon name="comment" size={13} />{task.comment_count}</span>{/if}
        {#each task.labels as label (label)}<span>@{label}</span>{/each}
        {#if showProject && where}
          <span class="project"><span class="dot" style:background={color(where.color)}></span>{where.name}</span>
        {/if}
      </span>
    {/if}
  </button>
  {#if !done}
    <div class="actions">
      <Popover label="Schedule">
        {#snippet button()}<Icon name="calendar" />{/snippet}
        {#snippet children(close)}<DatePicker value={schedule(task)} onchange={(value) => updateTask(task, value)} {close} />{/snippet}
      </Popover>
      <Popover label="More actions">
        {#snippet button()}<Icon name="more" />{/snippet}
        {#snippet children(close)}
          <PriorityMenu value={task.priority} onpick={(priority) => { updateTask(task, { priority }); close() }} />
          <div class="menu delete">
            <button type="button" class="danger" onclick={() => { close(); deleteTask(task) }}><Icon name="trash" size={16} />Delete task</button>
          </div>
        {/snippet}
      </Popover>
    </div>
  {/if}
  {#if assignee}<Avatar id={assignee.id} name={assignee.name} />{/if}
</div>
{#if !card && children.some((child) => !child.completed_at)}
  <div class="children">
    {#each children.filter((child) => !child.completed_at) as child (child.id)}<Self task={child} />{/each}
  </div>
{/if}

<style>
  .task { display: flex; align-items: flex-start; gap: 10px; padding: 9px 2px; border-bottom: 1px solid var(--line); position: relative; }
  .card { background: var(--bg-raised); border: 1px solid var(--line); border-radius: 9px; padding: 9px 10px; }
  .children { padding-left: 29px; }
  .check {
    display: grid; place-items: center; width: 19px; height: 19px; margin-top: 1px; flex: none;
    border: 1.5px solid var(--color); border-radius: 50%; color: transparent; position: relative;
  }
  /* A larger target for fingers. */
  .check::after { content: ''; position: absolute; inset: -9px; }
  .check.important { border-width: 2px; background: color-mix(in srgb, var(--color) 14%, transparent); }
  .check:hover { color: var(--color); }
  .done .check { background: var(--color); color: var(--bg); }
  .done .content { text-decoration: line-through; color: var(--muted); }
  .main { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .content { overflow-wrap: anywhere; }
  .description { color: var(--muted); font-size: 13px; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 10px; font-size: 12.5px; color: var(--muted); }
  .meta > span { display: inline-flex; align-items: center; gap: 4px; }
  .meta .dot { width: 8px; height: 8px; }
  .meta .overdue { color: var(--danger); }
  .meta .today { color: var(--today); }
  .meta .soon { color: var(--soon); }
  .actions { display: flex; margin: -4px 0; opacity: 0; }
  .task:hover .actions, .actions:focus-within, .actions:has(:global([aria-expanded='true'])) { opacity: 1; }
  .card .actions { position: absolute; top: 8px; right: 6px; background: var(--bg-raised); border-radius: 6px; }
  .delete { border-top: 1px solid var(--line); }
  @media (hover: none) { .actions { display: none; } }
</style>
