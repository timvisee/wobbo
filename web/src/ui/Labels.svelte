<script lang="ts">
  // All labels, to change or delete them.
  import { confirmDeleteLabel } from '../lib/actions'
  import { allLabels, labelSettings, openTasks } from '../lib/store.svelte'
  import { labelColor } from '../lib/theme.svelte'
  import Icon from './Icon.svelte'
  import LabelDialog from './LabelDialog.svelte'

  let editing = $state<{ name?: string }>()
  const counts = $derived.by(() => {
    const counts: Record<string, number> = {}
    for (const { labels } of openTasks()) for (const label of labels) counts[label] = (counts[label] ?? 0) + 1
    return counts
  })
</script>

<section>
  <h2><Icon name="label" />Labels</h2>
  <p class="muted">Add a label to a task by typing <code>@name</code>. Colors and favorites are just for you.</p>
  <ul>
    {#each allLabels() as name (name)}
      <li class="row">
        <span class="icon" style:color={labelColor(name)}><Icon name="label" /></span>
        <a class="grow truncate" href="/label/{encodeURIComponent(name)}">{name}</a>
        {#if labelSettings(name)?.favorite}<span class="small muted">Favorite</span>{/if}
        <span class="small muted">{counts[name] ?? 0} open</span>
        <button type="button" class="icon-btn" title="Edit" aria-label="Edit label {name}" onclick={() => (editing = { name })}><Icon name="edit" /></button>
        <button type="button" class="icon-btn" title="Delete" aria-label="Delete label {name}" onclick={() => confirmDeleteLabel(name)}><Icon name="trash" /></button>
      </li>
    {/each}
  </ul>
  <button type="button" class="btn" onclick={() => (editing = {})}><Icon name="plus" size={16} />New label</button>
</section>
{#if editing}<LabelDialog name={editing.name} onclose={() => (editing = undefined)} />{/if}

<style>
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { margin: 10px 0 16px; }
  li { gap: 10px; padding: 7px 0; border-bottom: 1px solid var(--line-soft); }
  .icon { display: grid; }
  a:hover { text-decoration: underline; }
  code { font: 13px ui-monospace, monospace; background: var(--bg-hover); border-radius: 4px; padding: 1px 5px; }
</style>
