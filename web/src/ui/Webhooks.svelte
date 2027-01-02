<script lang="ts">
  // Addresses of other services, that are told when something changes.
  import { givesFocusBack } from '../lib/focus'
  import { api } from '../lib/api'
  import { formatMoment } from '../lib/dates'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { activeProjects, project } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { showError, toast } from '../lib/toasts.svelte'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  interface Webhook {
    id: string
    name: string
    url: string
    events: string[]
    project_ids: string[] | null
    enabled: boolean
    /** Why it was turned off by the server. */
    problem: string | null
    waiting: number
    last: { at: number; error: string | null } | null
  }
  interface Delivery {
    id: string
    event: string
    created_at: number
    attempts: number
    next_at: number
    finished_at: number | null
    error: string | null
  }

  const EVENTS: Record<string, string> = {
    'task.added': 'Task added',
    'task.changed': 'Task changed',
    'task.completed': 'Task completed',
    'task.reopened': 'Task reopened',
    'task.deleted': 'Task deleted',
    'task.assigned': 'Task assigned',
    'comment.added': 'Comment added',
  }
  const names: Record<string, string> = { ...EVENTS, 'project.changed': 'Many tasks changed', 'webhook.test': 'Test' }

  let data = $state<{ allowed: boolean; local: boolean; webhooks: Webhook[] }>()
  /** The one with its deliveries shown. */
  let open = $state('')
  let deliveries = $state<Delivery[]>()
  const load = () => api<typeof data>('GET', '/me/webhooks').then((result) => (data = result)).catch(showError)
  load()

  async function refresh() {
    const id = open
    try {
      const [list, recent] = await Promise.all([
        api<typeof data>('GET', '/me/webhooks'),
        id ? api<Delivery[]>('GET', `/me/webhooks/${id}/deliveries`) : undefined,
      ])
      data = list
      if (id === open) deliveries = recent
    } catch {
      // Try again next time.
    }
  }
  // Things happen while looking at it.
  const busy = $derived(!!open || !!data?.webhooks.some((webhook) => webhook.enabled && webhook.waiting))
  $effect(() => {
    if (!busy) return
    const timer = setInterval(() => document.hidden || refresh(), 3000)
    return () => clearInterval(timer)
  })
  function show(webhook: Webhook) {
    open = open === webhook.id ? '' : webhook.id
    deliveries = undefined
    if (open) refresh()
  }

  /** What is being changed, without an ID when it is new. */
  let form = $state<{ id?: string; name: string; url: string; events: string[]; limited: boolean; projects: string[] }>()
  /** Only known right after creating it. */
  let secret = $state('')
  let testing = $state('')
  let saving = $state(false)

  function edit(webhook?: Webhook) {
    secret = ''
    form = {
      id: webhook?.id,
      name: webhook?.name ?? '',
      url: webhook?.url ?? '',
      events: [...(webhook?.events ?? Object.keys(EVENTS))],
      limited: !!webhook?.project_ids,
      // Without those that are gone, which the server refuses.
      projects: webhook?.project_ids?.filter((id) => project(id)) ?? [],
    }
  }
  /** Also archived ones that were chosen before. */
  const choices = $derived([...activeProjects(), ...(form?.projects ?? []).map(project).filter((one) => one !== undefined && one.archived).map((one) => one!)])
  async function save(event: SubmitEvent) {
    event.preventDefault()
    if (!form) return
    if (!form.events.length) return toast('Choose at least one event', { error: true })
    if (form.limited && !form.projects.length) return toast('Choose at least one project', { error: true })
    if (saving) return
    saving = true
    await send()
    saving = false
  }
  async function send() {
    if (!form) return
    const { id, name, url, events } = form
    const body = { name, url, events, project_ids: form.limited ? form.projects : null }
    if (id) {
      if (!(await request('PATCH', `/me/webhooks/${id}`, body))) return
    } else {
      const created = await request<{ secret: string }>('POST', '/me/webhooks', body)
      if (!created) return
      secret = created.secret
    }
    form = undefined
    load()
  }
  async function toggle(webhook: Webhook, input: HTMLInputElement) {
    // Shows how it still is when that fails.
    if (!(await request('PATCH', `/me/webhooks/${webhook.id}`, { enabled: !webhook.enabled }))) input.checked = webhook.enabled
    refresh()
  }
  async function test(webhook: Webhook) {
    testing = webhook.id
    const result = await request<{ error: string | null }>('POST', `/me/webhooks/${webhook.id}/test`)
    testing = ''
    if (!result) return
    if (result.error) toast(result.error, { error: true })
    else toast('The test arrived')
    refresh()
  }
  async function renew() {
    const id = form?.id
    if (!id || !(await askFirst({ title: `Make a new secret for ${quoted(form!.name)}?`, text: 'The current one stops working right away.', button: 'Make new secret', danger: true }))) return
    const renewed = await request<{ secret: string }>('POST', `/me/webhooks/${id}/secret`)
    if (!renewed) return
    // The form stays, as it can have changes that aren't saved.
    secret = renewed.secret
  }
  async function remove(webhook: Webhook) {
    if (!(await askFirst({ title: `Delete the webhook ${quoted(webhook.name)}?`, text: 'It won’t hear about changes anymore.', button: 'Delete webhook', danger: true }))) return
    if (open === webhook.id) open = ''
    await request('DELETE', `/me/webhooks/${webhook.id}`)
    load()
  }
  async function resend(webhook: Webhook, delivery: Delivery) {
    if (await request('POST', `/me/webhooks/${webhook.id}/deliveries/${delivery.id}/resend`)) refresh()
  }

  const scope = ({ project_ids }: Webhook) =>
    project_ids ? project_ids.map((id) => project(id)?.name ?? 'Unknown project').join(', ') || 'Projects that are gone' : 'All projects'
  const status = ({ finished_at, error, attempts, next_at }: Delivery) => {
    if (finished_at) return error ?? 'Delivered'
    if (!attempts) return 'Waiting'
    return `${error}. Trying again ${next_at > Date.now() + 60_000 ? `at ${formatMoment(next_at)}` : 'soon'}`
  }
</script>

{#if data?.allowed}
  <section>
    <h2><Icon name="bell" />Webhooks</h2>
    <p class="muted">Tell other services right away when something changes. They get a request at an address of your choice.</p>
    {#if secret}
      <div class="new">
        <strong>Copy the secret now, it won’t be shown again</strong>
        <p class="small muted">Use it to check that requests really come from here.</p>
        <CopyLink link={secret} label="Webhook secret" />
      </div>
    {/if}
    {#if data.webhooks.length}
      <ul>
        {#each data.webhooks as webhook (webhook.id)}
          <li {@attach givesFocusBack}>
            <div class="row top">
              <div class="grow">
                <strong>{webhook.name}</strong>
                <p class="small muted url">{webhook.url}</p>
                <p class="small muted">{webhook.events.length === Object.keys(EVENTS).length ? 'All events' : webhook.events.map((event) => EVENTS[event]).join(', ')} · {scope(webhook)}</p>
              </div>
              <button type="button" class="icon-btn" aria-label="Edit {webhook.name}" title="Edit" onclick={() => edit(webhook)}><Icon name="edit" size={17} /></button>
              <button type="button" class="icon-btn" aria-label="Delete {webhook.name}" title="Delete" onclick={() => remove(webhook)}><Icon name="trash" size={17} /></button>
            </div>
            {#if webhook.problem}
              <p class="problem small" role="alert">{webhook.problem} Turn it on again once that’s fixed.</p>
            {/if}
            <div class="row controls small">
              <label class="row"><input type="checkbox" role="switch" checked={webhook.enabled} onchange={(event) => toggle(webhook, event.currentTarget)} aria-label="{webhook.name} is on" />{webhook.enabled ? 'On' : 'Off'}</label>
              <button type="button" class="link" aria-busy={testing === webhook.id} disabled={!!testing} onclick={() => test(webhook)}>{testing === webhook.id ? 'Sending…' : 'Send a test'}</button>
              <button type="button" class="link" aria-expanded={open === webhook.id} onclick={() => show(webhook)}>Deliveries</button>
              <span class={['status', webhook.last?.error ? 'failed' : 'muted']}>
                {#if webhook.waiting}{webhook.waiting} waiting{:else if webhook.last}{webhook.last.error ? 'Last one failed' : `Delivered ${formatMoment(webhook.last.at)}`}{:else}Nothing sent yet{/if}
              </span>
            </div>
            {#if open === webhook.id && !deliveries}<Loading small />
            {:else if open === webhook.id && deliveries}
              {#if deliveries.length}
                <ol class="small" aria-label="Deliveries of {webhook.name}">
                  {#each deliveries as delivery (delivery.id)}
                    <li>
                      <span class={['dot', delivery.finished_at ? (delivery.error ? 'bad' : 'good') : 'busy']}></span>
                      <div class="grow">{names[delivery.event] ?? delivery.event} <span class="muted">{formatMoment(delivery.created_at)}</span>
                        <p class={delivery.error ? 'failed' : 'muted'}>{status(delivery)}</p></div>
                      {#if webhook.enabled && delivery.event !== 'webhook.test' && (delivery.finished_at || delivery.attempts)}
                        <button type="button" class="link" onclick={() => resend(webhook, delivery)}>{delivery.finished_at ? 'Send again' : 'Try now'}</button>
                      {/if}
                    </li>
                  {/each}
                </ol>
              {:else}
                <p class="small muted none">Nothing was sent in the last week.</p>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if form}
      <form onsubmit={save} {@attach givesFocusBack}>
        <label class="stack">Name<input class="field" required maxlength="100" placeholder="Who is it for?" bind:value={form.name} {@attach (element) => element.focus()} /></label>
        <label class="stack">Address<input class="field" type="url" required maxlength="2000" placeholder="https://" bind:value={form.url} aria-describedby="webhook-address" /></label>
        <p id="webhook-address" class="small muted hint">{data.local ? 'Can be on your own network too, such as http://homeassistant.local:8123.' : 'Has to be public. Only administrators may be able to use addresses on the network of the server.'}</p>
        <fieldset>
          <legend>Events</legend>
          <div class="events">
            {#each Object.entries(EVENTS) as [value, label] (value)}<label class="option"><input type="checkbox" {value} bind:group={form.events} />{label}</label>{/each}
          </div>
        </fieldset>
        <fieldset>
          <legend>Projects</legend>
          <label class="option"><input type="radio" name="webhook-scope" value={false} bind:group={form.limited} />All projects, also new ones</label>
          <label class="option"><input type="radio" name="webhook-scope" value={true} bind:group={form.limited} />Only these</label>
          {#if form.limited}
            <div class="projects">
              {#each choices as { id, name } (id)}<label class="option"><input type="checkbox" value={id} bind:group={form.projects} />{name}</label>{/each}
            </div>
          {/if}
        </fieldset>
        <div class="row buttons">
          <button class="btn primary" disabled={saving}>{form.id ? 'Save' : 'Create webhook'}</button>
          <button type="button" class="btn" onclick={() => (form = undefined)}>Cancel</button>
          {#if form.id}<button type="button" class="link small" onclick={renew}>New secret</button>{/if}
        </div>
      </form>
    {:else}
      <button type="button" class="btn" onclick={() => edit()}><Icon name="plus" size={16} />New webhook</button>
    {/if}
  </section>
{/if}

<style>
  section { margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  ul { margin-top: 12px; }
  ul > li { padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  .top { align-items: flex-start; }
  .top .grow { min-width: 0; }
  .url { overflow-wrap: anywhere; }
  .controls { flex-wrap: wrap; gap: 6px 16px; margin-top: 8px; }
  .controls label { gap: 7px; cursor: pointer; }
  .status { margin-left: auto; }
  .failed { color: var(--danger); }
  .problem { margin-top: 8px; padding: 9px 12px; border: 1px solid var(--danger); border-radius: 8px; }
  ol { list-style: none; margin: 10px 0 0; padding: 0; max-height: 300px; overflow: auto; border-top: 1px solid var(--line-soft); }
  ol li { display: flex; align-items: baseline; gap: 10px; padding: 7px 6px 7px 0; }
  ol li + li { border-top: 1px solid var(--line-soft); }
  .none { margin-top: 10px; }
  .dot { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--muted); }
  .dot.good { background: var(--accent); }
  .dot.bad { background: var(--danger); }
  .btn { margin-top: 14px; }
  .new { display: grid; gap: 8px; margin-top: 14px; padding: 13px 15px; border: 1px solid var(--accent); border-radius: 10px; }
  form { display: grid; gap: 16px; max-width: 440px; margin-top: 16px; }
  .hint { margin-top: -10px; }
  fieldset { border: 0; margin: 0; padding: 0; display: grid; gap: 7px; }
  legend { padding: 0; margin-bottom: 7px; font-weight: 600; font-size: 14px; }
  .option { display: flex; align-items: baseline; gap: 9px; cursor: pointer; }
  .events { display: grid; grid-template-columns: 1fr 1fr; gap: 7px 14px; }
  .projects { display: grid; gap: 7px; max-height: 220px; overflow: auto; padding-left: 26px; }
  .buttons { gap: 8px; }
  .buttons .btn { margin: 0; }
  .buttons .link { margin-left: auto; }
</style>
