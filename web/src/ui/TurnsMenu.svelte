<script lang="ts">
  // Assign a task, or let people take turns. That needs a task that repeats, so
  // it's offered to make it do so.
  import { REPEATS, nextTurn, turnsOf, type Repeat } from '../lib/chores'
  import { MANY, findPeople } from '../lib/people'
  import { uses } from '../lib/settings.svelte'
  import { membersOf, store } from '../lib/store.svelte'
  import type { Task } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'
  import PersonMenu from './PersonMenu.svelte'

  interface Props {
    task: Pick<Task, 'project_id' | 'assignee_id' | 'turns' | 'recurrence'>
    onpick: (id: string | null) => void
    /** With how often to repeat from now on, if it doesn't yet. */
    onturns: (turns: string[], repeat?: Repeat) => void
    onskip?: () => void
    close: () => void
  }
  let { task, onpick, onturns, onskip, close }: Props = $props()

  let repeat = $state<Repeat>('week')
  let query = $state('')

  const members = $derived(membersOf(task.project_id))
  const turns = $derived(turnsOf(task, members))
  const next = $derived(nextTurn(task, members))
  const mine = $derived(task.assignee_id === store.user?.id)
  const current = $derived(members.find(({ id }) => id === task.assignee_id))

  /** Who take part, in order, while setting it up. */
  let chosen = $state<string[]>()
  /** Only the first time, not while searching. */
  let began = false
  function setUp() {
    began = false
    // In a small group most likely everyone, starting with who does it now.
    const everyone = members.map(({ id }) => id).sort((a, b) => Number(b === task.assignee_id) - Number(a === task.assignee_id))
    chosen = turns.length ? turns.map(({ id }) => id) : members.length > MANY ? everyone.slice(0, 1) : everyone
  }
  const found = $derived(findPeople(members, query))
  const placeOf = (id: string) => chosen!.indexOf(id) + 1
  const toggle = (id: string) => (chosen = chosen!.includes(id) ? chosen!.filter((other) => other !== id) : [...chosen!, id])
  function save(ids: string[]) {
    onturns(ids, ids.length && !task.recurrence ? repeat : undefined)
    close()
  }
</script>

{#if chosen}
  <div class="setup" role="group" aria-label="Take turns">
    <p class="small muted">Completing the task passes it on. Click people in the order they take turns.</p>
    {#if members.length > MANY}<div class="find"><input class="field" type="search" placeholder="Find someone" aria-label="Find someone" bind:value={query} /></div>{/if}
    <div class="menu">
      {#each found.shown as { id, name }, i (id)}
        <button type="button" aria-pressed={placeOf(id) > 0} aria-label={placeOf(id) ? `${name}, number ${placeOf(id)}` : name} onclick={() => toggle(id)}
          {@attach (element) => { if (i === 0 && !began) { began = true; element.focus() } }}>
          <Avatar {id} {name} /><span class="truncate">{name}</span>
          <span class={['place', { on: placeOf(id) }]}>{placeOf(id) || ''}</span>
        </button>
      {/each}
    </div>
    {#if found.more}<p class="small muted">{found.more} more, type to find them</p>{/if}
    {#if !task.recurrence}
      <label class="small">Repeat it
        <select class="field" bind:value={repeat}>{#each Object.entries(REPEATS) as [value, name]}<option {value}>{name}</option>{/each}</select>
      </label>
    {/if}
    <button type="button" class="btn primary" disabled={chosen.length < 2} onclick={() => save(chosen!)}>{chosen.length < 2 ? 'Pick at least two' : 'Take turns'}</button>
  </div>
{:else}
  <PersonMenu projectId={task.project_id} value={task.assignee_id} onpick={(id) => { onpick(id); close() }} />
  {#if turns.length || uses('chores')}
  <div class="menu more">
    <hr />
    {#if turns.length && next}
      {#if onskip && current && next.id !== current.id}
        <button type="button" onclick={() => { onskip(); close() }}><Icon name="right" size={16} /><span class="truncate">{mine ? 'Skip my turn' : `Skip ${current.name}’s turn`}</span><span class="end small muted truncate">then {next.name}</span></button>
      {/if}
      <button type="button" onclick={setUp}><Icon name="edit" size={16} />Change turns…</button>
      <button type="button" onclick={() => save([])}><Icon name="close" size={16} />Stop taking turns</button>
    {:else}
      <button type="button" onclick={setUp}><Icon name="repeat" size={16} />Take turns…</button>
    {/if}
  </div>
  {/if}
{/if}

<style>
  .setup { width: 250px; }
  .setup p { padding: 11px 14px 0; }
  .find { padding: 9px 14px 0; }
  .find .field { width: 100%; }
  .setup label { display: flex; align-items: center; gap: 9px; padding: 2px 14px 9px; white-space: nowrap; }
  .setup .field { min-width: 0; padding: 5px 8px; }
  .setup .btn { width: calc(100% - 20px); justify-content: center; margin: 3px 10px 10px; }
  .more { padding-top: 0; }
  .more hr { margin-top: 0; }
  .more .end { max-width: 110px; color: var(--muted); }
  .place { display: grid; place-items: center; width: 20px; height: 20px; margin-left: auto; border: 1px solid var(--line); border-radius: 50%; font-size: 12px; font-weight: 650; }
  .on { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
</style>
