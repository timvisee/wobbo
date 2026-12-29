<script lang="ts">
  // Assign a task, and take turns when it repeats.
  import { setTurns, skipTurn } from '../lib/actions'
  import { nextTurn, turnsOf } from '../lib/chores'
  import { membersOf, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'
  import PersonMenu from './PersonMenu.svelte'

  let { task, onpick, close }: { task: Task; onpick: (id: string | null) => void; close: () => void } = $props()

  const members = $derived(membersOf(task.project_id))
  const turns = $derived(turnsOf(task, members))
  const next = $derived(nextTurn(task, members))
  const mine = $derived(task.assignee_id === store.user?.id)
  const current = $derived(members.find(({ id }) => id === task.assignee_id))

  /** Who take part, in order, while setting it up. */
  let chosen = $state<string[]>()
  function setUp() {
    // Most likely everyone, starting with who does it now.
    const everyone = members.map(({ id }) => id).sort((a, b) => Number(b === task.assignee_id) - Number(a === task.assignee_id))
    chosen = turns.length ? turns.map(({ id }) => id) : everyone
  }
  const placeOf = (id: string) => chosen!.indexOf(id) + 1
  const toggle = (id: string) => (chosen = chosen!.includes(id) ? chosen!.filter((other) => other !== id) : [...chosen!, id])
  function save(ids: string[]) {
    setTurns(task, ids)
    close()
  }
</script>

{#if chosen}
  <div class="setup" role="group" aria-label="Take turns">
    <p class="small muted">Completing the task passes it on. Click people in the order they take turns.</p>
    <div class="menu">
      {#each members as { id, name }, i (id)}
        <button type="button" aria-pressed={placeOf(id) > 0} aria-label={placeOf(id) ? `${name}, number ${placeOf(id)}` : name} onclick={() => toggle(id)}
          {@attach (element) => { if (i === 0) element.focus() }}>
          <Avatar {id} {name} /><span class="truncate">{name}</span>
          <span class={['place', { on: placeOf(id) }]}>{placeOf(id) || ''}</span>
        </button>
      {/each}
    </div>
    <button type="button" class="btn primary" disabled={chosen.length < 2} onclick={() => save(chosen!)}>{chosen.length < 2 ? 'Pick at least two' : 'Take turns'}</button>
  </div>
{:else}
  <PersonMenu projectId={task.project_id} value={task.assignee_id} {onpick} />
  <div class="menu more">
    <hr />
    {#if turns.length && next}
      {#if current && next.id !== current.id}
        <button type="button" onclick={() => { skipTurn(task); close() }}><Icon name="right" size={16} /><span class="truncate">{mine ? 'Skip my turn' : `Skip ${current.name}’s turn`}</span><span class="end small muted truncate">then {next.name}</span></button>
      {/if}
      <button type="button" onclick={setUp}><Icon name="edit" size={16} />Change turns…</button>
      <button type="button" onclick={() => save([])}><Icon name="close" size={16} />Stop taking turns</button>
    {:else}
      <button type="button" onclick={setUp}><Icon name="repeat" size={16} />Take turns…</button>
    {/if}
  </div>
{/if}

<style>
  .setup { width: 250px; }
  .setup p { padding: 11px 14px 0; }
  .setup .btn { width: calc(100% - 20px); justify-content: center; margin: 3px 10px 10px; }
  .more { padding-top: 0; }
  .more hr { margin-top: 0; }
  .more .end { max-width: 110px; color: var(--muted); }
  .place { display: grid; place-items: center; width: 20px; height: 20px; margin-left: auto; border: 1px solid var(--line); border-radius: 50%; font-size: 12px; font-weight: 650; }
  .on { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
</style>
