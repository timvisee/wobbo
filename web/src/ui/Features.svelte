<script lang="ts">
  // Turn off what someone doesn't use, for a calmer app.
  import { isFlexible, turnsOf } from '../lib/chores'
  import { FEATURES, type Feature } from '../lib/features'
  import { updateSettings, uses } from '../lib/settings.svelte'
  import { membersOf, openTasks, store, waitingTasks } from '../lib/store.svelte'
  import Icon from './Icon.svelte'

  const tasks = (count: number) => (count === 1 ? '1 task still uses this, and keeps working' : `${count} tasks still use this, and keep working`)
  /** What is left of a feature that is off, so that it's no surprise. */
  function left(feature: Feature): string {
    if (feature === 'templates') {
      const { length } = store.templates
      return length ? `Your ${length === 1 ? 'template is' : `${length} templates are`} kept` : ''
    }
    if (feature === 'statistics') return 'What you complete still counts, for when you turn it on again'
    const count =
      feature === 'waiting' ? waitingTasks().length
      : feature === 'chores' ? openTasks().filter((task) => isFlexible(task) || turnsOf(task, membersOf(task.project_id)).length).length
      : 0
    return count ? tasks(count) : ''
  }
</script>

<section aria-labelledby="features">
  <h2 id="features"><Icon name="toggle" />Features</h2>
  <p class="muted">Turn off what you don’t use. This is just for you, and you can turn it on again at any time.</p>
  {#each Object.entries(FEATURES) as [key, { icon, name, about }] (key)}
    {@const feature = key as Feature}
    {@const kept = uses(feature) ? '' : left(feature)}
    <label class={['setting', { off: !uses(feature) }]}>
      <Icon name={icon} />
      <span class="grow"><strong>{name}</strong><span class="muted small">{about}{#if kept}.{' '}<em>{kept}.</em>{/if}</span></span>
      <input type="checkbox" checked={uses(feature)} onchange={(event) => updateSettings({ [`feature_${feature}`]: event.currentTarget.checked })} />
    </label>
  {/each}
</section>

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg), label > :global(svg) { flex: none; color: var(--accent); }
  .off > :global(svg) { color: var(--muted); }
  .setting { display: flex; align-items: center; gap: 13px; min-height: 58px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  strong { display: block; font-weight: 500; }
  em { font-style: normal; color: var(--text); }
</style>
