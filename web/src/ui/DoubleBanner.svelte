<script lang="ts">
  // Shown when someone has the same project as another person, such as when both
  // imported it from the same place. They can merge theirs into the other.
  import { askFirst, quoted } from '../lib/question.svelte'
  import { go } from '../lib/router.svelte'
  import { project, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import { describeMerge, type Merged } from '../lib/doubles'
  import type { Double } from '../lib/types'
  import Icon from './Icon.svelte'

  let { double, here, stay }: { double: Double; /** The project that this is shown on. */ here?: string; /** Don't go to the project after merging, as there can be more to do. */ stay?: boolean } = $props()
  let busy = $state(false)
  const mine = $derived(project(double.project_id))

  async function merge() {
    const { project_id, other_id, owner } = double
    const input = { project_id, into: other_id }
    busy = true
    const preview = await request<Merged>('POST', '/me/doubles', { ...input, preview: true })
    busy = false
    if (!preview || !(await askFirst({ title: `Merge ${quoted(mine?.name ?? double.name)} into the one of ${owner}?`, text: describeMerge(preview, owner), button: 'Merge projects' }))) return
    busy = true
    const done = await request<Merged>('POST', '/me/doubles', input)
    busy = false
    if (!done) return
    if (!stay) go(`/project/${other_id}`, !!here)
    toast(`Merged. You and ${owner} now use the same project`)
  }
  async function keep() {
    const { project_id, other_id } = double
    if (!(await askFirst({ title: 'Keep both projects?', text: 'Each stays as it is, and Wobbo doesn’t ask this again.', button: 'Keep both' }))) return
    await request('DELETE', '/me/doubles', { project_id, into: other_id })
  }
</script>

{#if mine && store.user}
  <div class="banner" role="status">
    <p>
      <strong>{here ? 'You have this project twice' : `You have ${quoted(mine.name)} twice`}</strong>
      One is yours and one is of {double.owner}. Merge them to work in the same project together.
    </p>
    <div class="row">
      <button type="button" class="btn primary merge" aria-busy={busy} disabled={busy} onclick={merge}><Icon name="users" size={16} />Merge…</button>
      <button type="button" class="btn" disabled={busy} onclick={keep}>Keep both</button>
    </div>
  </div>
{/if}

<style>
  .banner { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; padding: 12px 14px; margin-bottom: 18px; border-radius: 10px; background: var(--accent-soft); }
  p { flex: 1 1 300px; margin: 0; overflow-wrap: anywhere; }
  strong { display: block; }
  .merge { display: flex; align-items: center; gap: 7px; }
</style>
