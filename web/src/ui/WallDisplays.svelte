<script lang="ts">
  // Screens that show who does what, for the settings.
  import { givesFocusBack } from '../lib/focus'
  import { api } from '../lib/api'
  import { formatDate, localDate } from '../lib/dates'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { activeProjects, allLabels, project, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import { GROUPINGS, type Grouping } from '../wall/wall'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import LabelPicker from './LabelPicker.svelte'
  import Loading from './Loading.svelte'

  interface Display {
    id: string
    token: string
    name: string
    theme: string
    clock: string
    project_ids: string[] | null
    group_by: Grouping
    /** Everything when empty. */
    labels: string[]
    timezone: string | null
    last_used_at: number | null
  }

  let displays = $state<Display[]>([])
  let loading = $state(true)
  let error = $state('')
  const load = () => api<Display[]>('GET', '/me/walls').then((result) => { displays = result; error = '' }).catch((failure) => (error = failure.message)).finally(() => (loading = false))
  load()

  /** The one that is being changed, or `new`. */
  let editing = $state<string | null>(null)
  let name = $state('')
  let theme = $state('auto')
  let clock = $state('auto')
  const here = Intl.DateTimeFormat().resolvedOptions().timeZone
  let timezone = $state(here)
  /** Also the one that was chosen, as browsers have different names for some. */
  const zones = $derived([...new Set([timezone, here, ...Intl.supportedValuesOf('timeZone')])].sort())
  let limited = $state(false)
  let chosen = $state<string[]>([])
  let grouping = $state<Grouping>('person')
  let labeled = $state(false)
  let labels = $state<string[]>([])
  let before = $state<string[]>([])
  /** Also those that are no longer on any task. Others can still be loading when the form opens. */
  const known = $derived([...new Set([...before, ...allLabels()])].sort((a, b) => a.localeCompare(b)))

  function edit(display?: Display) {
    editing = display?.id ?? 'new'
    name = display?.name ?? ''
    theme = display?.theme ?? 'auto'
    clock = display?.clock ?? 'auto'
    timezone = display?.timezone ?? here
    limited = !!display?.project_ids
    grouping = display?.group_by ?? 'person'
    labels = [...(display?.labels ?? [])]
    labeled = labels.length > 0
    before = [...labels]
    chosen = display?.project_ids?.filter((id) => project(id)) ?? []
  }
  let saving = $state(false)
  /** Also archived ones that were chosen before. */
  const choices = $derived([...activeProjects(), ...chosen.map(project).filter((one) => one !== undefined && one.archived).map((one) => one!)])
  async function save(event: SubmitEvent) {
    event.preventDefault()
    if (limited && !chosen.length) return toast('Choose at least one project', { error: true })
    if (labeled && !labels.length) return toast('Choose at least one label', { error: true })
    const input = { name: name.trim() || 'Kitchen', theme, clock, timezone, project_ids: limited ? chosen : null, group_by: grouping, labels: labeled ? labels : [] }
    if (saving) return
    saving = true
    const saved = editing === 'new' ? await request('POST', '/me/walls', input) : await request('PUT', `/me/walls/${editing}`, input)
    saving = false
    if (!saved) return
    editing = null
    await load()
  }
  async function remove(display: Display) {
    if (!(await askFirst({ title: `Delete the display ${quoted(display.name)}?`, text: 'Screens that show it stop working.', button: 'Delete display', danger: true }))) return
    await request('DELETE', `/me/walls/${display.id}`)
    await load()
  }
  const address = ({ token }: Display) => `${location.origin}/wall/${token}`
  const details = (display: Display) => [scope(display), display.labels.map((label) => `@${label}`).join(' '), display.group_by === 'none' ? 'one list' : `by ${GROUPINGS[display.group_by].toLowerCase()}`].filter(Boolean).join(' · ')
  const scope = ({ project_ids }: Display) => (project_ids ? project_ids.map((id) => project(id)?.name).filter(Boolean).join(', ') || 'Projects that are gone' : 'All projects')
</script>

{#snippet form()}
  <form onsubmit={save} {@attach givesFocusBack}>
    <label class="stack">Name<input class="field" maxlength="100" placeholder="Kitchen" bind:value={name} {@attach (element) => element.focus()} /></label>
    <fieldset>
      <legend>Projects</legend>
      <label class="row"><input type="radio" name="wall-scope" value={false} bind:group={limited} />All projects, also new ones</label>
      <label class="row"><input type="radio" name="wall-scope" value={true} bind:group={limited} />Only these</label>
      {#if limited}
        <div class="projects">{#each choices as { id, name } (id)}<label class="row"><input type="checkbox" value={id} bind:group={chosen} />{name}</label>{/each}</div>
      {/if}
    </fieldset>
    <fieldset>
      <legend>Tasks</legend>
      <label class="row"><input type="radio" name="wall-labels" value={false} bind:group={labeled} />All tasks</label>
      <label class="row"><input type="radio" name="wall-labels" value={true} bind:group={labeled} disabled={!known.length} />Only with one of these labels</label>
      {#if labeled}
        <LabelPicker label="Labels to show" {known} create={false} bind:value={labels} />
      {:else if !known.length}<p class="small muted">You have no labels yet.</p>{/if}
    </fieldset>
    <label class="stack">Columns
      <select class="field" bind:value={grouping}>{#each Object.entries(GROUPINGS) as [value, title] (value)}<option {value}>{title}</option>{/each}</select>
    </label>
    <div class="pair">
      <label class="stack">Theme
        <select class="field" bind:value={theme}><option value="auto">Dark in the evening</option><option value="light">Light</option><option value="dark">Dark</option></select>
      </label>
      <label class="stack">Clock
        <select class="field" bind:value={clock}><option value="auto">Automatic</option><option value="24">24 hours</option><option value="12">12 hours</option></select>
      </label>
    </div>
    <label class="stack">Time zone of the screen
      <select class="field" bind:value={timezone}>{#each zones as zone (zone)}<option value={zone}>{zone.replaceAll('_', ' ')}</option>{/each}</select>
    </label>
    <div class="row"><button class="btn primary" disabled={saving}>{editing === 'new' ? 'Create display' : 'Save'}</button><button type="button" class="btn" onclick={() => (editing = null)}>Cancel</button></div>
  </form>
{/snippet}

<section>
  <h2><Icon name="devices" />Wall display</h2>
  <p class="muted">A page for a screen in the kitchen or hallway, showing who does what today. Open its private link on that screen. Anyone who has the link can see these tasks.</p>
  {#if loading}<Loading small />{/if}
  {#if error}<p class="muted" role="alert">Your displays couldn’t be loaded: {error}</p>{/if}
  {#if displays.length}
    <ul>
      {#each displays as display (display.id)}
        <li {@attach givesFocusBack}>
          {#if editing === display.id}
            {@render form()}
          {:else}
            <div class="row">
              <div class="grow">
                <strong>{display.name}</strong>
                <p class="small muted">{details(display)} · {display.last_used_at ? `Last used ${formatDate(localDate(display.last_used_at), store.today).toLowerCase()}` : 'Not used yet'}</p>
              </div>
              <a class="btn" href={address(display)} target="_blank">Preview</a>
              <button type="button" class="icon-btn" title="Edit" aria-label="Edit {display.name}" onclick={() => edit(display)}><Icon name="edit" size={17} /></button>
              <button type="button" class="icon-btn" title="Delete" aria-label="Delete {display.name}" onclick={() => remove(display)}><Icon name="trash" size={17} /></button>
            </div>
            <CopyLink link={address(display)} label="Display link" opens={display.name} />
          {/if}
        </li>
      {/each}
    </ul>
    {#if !isSecureContext}<p class="small muted">Set the screen itself to stay on, as browsers only let this page do that with HTTPS.</p>{/if}
  {/if}
  {#if editing === 'new'}{@render form()}{:else}<button type="button" class="btn new" onclick={() => edit()}><Icon name="plus" size={16} />New display</button>{/if}
</section>

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { margin-top: 8px; }
  li { display: grid; gap: 8px; padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  form { display: grid; gap: 15px; max-width: 440px; margin-top: 12px; }
  fieldset { display: grid; gap: 7px; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; margin-bottom: 7px; font-weight: 600; font-size: 14px; }
  .projects { display: grid; gap: 7px; max-height: 220px; overflow: auto; padding-left: 26px; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .pair .field { min-width: 0; height: 40px; }
  .new { margin-top: 12px; }
  ul + p { margin-top: 8px; }
</style>
