<script lang="ts">
  // What the app looks like, with made-up tasks. Uses the same elements as the real
  // one, so that all styles apply. Nothing in here can be used.
  import { newTask } from '../lib/actions'
  import { addDays } from '../lib/dates'
  import { store } from '../lib/store.svelte'
  import Icon from './Icon.svelte'
  import TaskItem from './TaskItem.svelte'

  const sample = (id: string, content: string, input = {}) => ({ ...newTask({ id: `sample-${id}`, content, project_id: 'sample', ...input }, [], 0), ...input })
  const tasks = $derived([
    sample('a', 'Water the plants', { due_date: store.today, recurrence: 'FREQ=DAILY;INTERVAL=3', priority: 2 }),
    sample('b', 'Book a table for Friday', { due_date: addDays(store.today, 1), due_time: '18:30', priority: 1 }),
    sample('c', 'Return the library books', { due_date: addDays(store.today, -1), description: 'The one about birds is upstairs' }),
    sample('d', 'Plan the garden', { labels: ['outside'], priority: 3 }),
    sample('e', 'Buy light bulbs', { completed_at: 1 }),
  ])
</script>

<div class="app preview" inert aria-hidden="true">
  <aside>
    <nav>
      <span class="link add"><Icon name="plus" size={15} />Add task</span>
      <!-- svelte-ignore a11y_missing_attribute -->
      <a><Icon name="inbox" size={16} />Inbox</a>
      <!-- svelte-ignore a11y_missing_attribute -->
      <a class="active"><Icon name="today" size={16} />Today</a>
      <!-- svelte-ignore a11y_missing_attribute -->
      <a><Icon name="upcoming" size={16} />Upcoming</a>
      <small>Projects</small>
      <!-- svelte-ignore a11y_missing_attribute -->
      <a><span class="dot"></span>Home</a>
    </nav>
  </aside>
  <main>
    <h1>Today</h1>
    {#each tasks as task (task.id)}<TaskItem {task} />{/each}
    <span class="btn primary">Add task</span>
  </main>
</div>

<style>
  .preview { display: grid; grid-template-columns: 124px minmax(0, 1fr); overflow: hidden; border: 1px solid var(--line); border-radius: 12px; user-select: none; }
  aside { background: var(--bg-side); }
  nav { display: grid; gap: 1px; padding: 12px 7px; font-size: 13px; }
  a { display: flex; align-items: center; gap: 7px; padding: 6px 7px; border-radius: 7px; }
  .active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .add { display: flex; align-items: center; gap: 7px; padding: 6px 7px; }
  small { padding: 10px 7px 3px; color: var(--muted); font-size: 12px; font-weight: 600; }
  .dot { width: 9px; height: 9px; margin: 0 3px; background: var(--p3); }
  main { min-width: 0; padding: 16px 18px 18px; background: var(--bg); }
  h1 { margin-bottom: 8px; font-size: 20px; }
  .btn { display: inline-block; margin-top: 12px; }
  main :global(.actions) { display: none; }
  @media (max-width: 760px) {
    .preview { height: 205px; grid-template-columns: 104px minmax(0, 1fr); }
    main { padding: 10px 14px; }
    h1 { font-size: 17px; margin-bottom: 2px; }
  }
</style>
