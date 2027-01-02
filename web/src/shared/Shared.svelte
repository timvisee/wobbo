<script lang="ts">
  import { plainOf } from '../lib/prose'
  import { tick } from 'svelte'
  import { prefersReducedMotion } from 'svelte/motion'
  import { fly } from 'svelte/transition'
  import { markFresh } from '../lib/fresh.svelte'
  import { newId } from '../lib/id'
  import { isDrawing, tintOf } from '../lib/looks'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { parse, type Ignored } from '../lib/quickadd'
  import { toRestore } from '../lib/reopened'
  import { remembered, store } from '../lib/store.svelte'
  import { color } from '../lib/theme.svelte'
  import { toast } from '../lib/toasts.svelte'
  import AskDialog from '../ui/AskDialog.svelte'
  import Icon from '../ui/Icon.svelte'
  import LookHeader from '../ui/LookHeader.svelte'
  import { dialogs } from '../ui/Modal.svelte'
  import Mascot from '../ui/Mascot.svelte'
  import TaskText from '../ui/TaskText.svelte'
  import Toasts from '../ui/Toasts.svelte'
  import Details from './Details.svelte'
  import Edit from './Edit.svelte'
  import Row from './Row.svelte'
  import type { Change, Details as Input, Draft, GuestTask } from './changes'
  import { account, change, current, guest, incognito, unlock } from './guest.svelte'
  import Loading from '../ui/Loading.svelte'
  import { copy } from '../lib/clipboard'
  import { linesOf } from '../lib/lines'
  import { momentIn } from '../wall/wall'

  const PROJECT = 'shared'
  const view = $derived(current())
  const can = $derived(view?.can ?? { view: false, add: false, change: false, complete: false })
  const name = remembered('guest-name', '')
  /** Whether someone found out how this works, on this device. */
  const knows = remembered<'' | 'yes'>('guest-knows', '')
  /** Goes away the next time, as the list would otherwise move while someone is tapping. */
  const explain = !knows.value
  const hint = $derived.by(() => {
    const ways = [can.add && 'add something below', can.complete && 'tap a circle to check it off', can.change && 'tap a name to change it'].filter(Boolean)
    return ways.length ? `You can ${new Intl.ListFormat('en', { type: 'conjunction' }).format(ways as string[])}. Everyone with this list sees it right away.` : ''
  })
  $effect(() => { if (guest.waiting.length || guest.sent.length) knows.value = 'yes' })
  /** Whether saving takes long enough to mention it. */
  let slow = $state(false)
  $effect(() => {
    if (!guest.waiting.length) return void (slow = false)
    const timer = setTimeout(() => (slow = true), 2500)
    return () => clearTimeout(timer)
  })
  /** Use all of a large screen, on this device. */
  const wide = remembered<'' | 'yes'>('guest-wide', '')

  $effect(() => {
    if (!view) return
    document.title = `${view.title} · Wobbo`
    if (view.accent) document.documentElement.dataset.accent = view.accent
    // For the text field, which suggests these.
    store.sections = view.sections.map((section, position) => ({ ...section, position, project_id: PROJECT }))
  })

  const isTop = ({ parent_id }: GuestTask) => !parent_id || !view!.tasks.some(({ id }) => id === parent_id)
  const open = $derived(view?.tasks.filter((task) => isTop(task) && task.completed_at === null) ?? [])
  const done = $derived((view?.tasks.filter((task) => isTop(task) && task.completed_at !== null) ?? []).sort((a, b) => b.completed_at! - a.completed_at!))
  const groups = $derived([
    { id: null as string | null, name: '', tasks: open.filter((task) => !view!.sections.some(({ id }) => id === task.section_id)) },
    ...(view?.sections ?? []).map((section) => ({ ...section, tasks: open.filter((task) => task.section_id === section.id) })),
  ].filter(({ tasks }) => tasks.length))

  let opened = $state<string>()
  /** Someone is changing it, so that stays open when others complete it. */
  let changed = $state(false)
  const found = $derived(view?.tasks.find(({ id }) => id === opened))
  /** As it was, for when it goes away while someone is typing. */
  let last = $state.raw<GuestTask>()
  $effect(() => { if (found) last = found })
  const shown = $derived(found ?? (changed && last?.id === opened ? last : undefined))
  const show = (task: GuestTask) => (opened = task.id)
  const close = () => (opened = draft = undefined)
  let draft = $state.raw<Draft>()
  // Someone can turn it off in the meantime.
  $effect(() => {
    if (!view || can.change || !draft) return
    const typed = [draft.input.content, draft.input.description].filter(Boolean).join('\n')
    draft = undefined
    if (typed) toast('Changing tasks was turned off, so this wasn’t saved', { error: true, seconds: 600, action: { label: 'Copy', run: () => void copy(typed) } })
  })

  // Adding.

  let text = $state('')
  let note = $state('')
  let ignored = $state.raw<Ignored[]>([])
  let naming = $state(false)
  let field = $state<TaskText>()
  /** What was sent, for those who can't see it back in the list. */
  let added = $state.raw<{ id: string; content: string }[]>([])
  const arrived = $derived(added.filter(({ id }) => !guest.refused.includes(id)))
  const context = $derived({ today: view?.today ?? store.today, sections: store.sections, projectId: PROJECT, ignored, waiting: false })
  /** The time where the list is from, like its dates. */
  const time = () => {
    const { hour, minute } = momentIn(view?.timezone ?? '', Date.now())
    return [hour, minute].map((part) => `${part}`.padStart(2, '0')).join(':')
  }
  const parsed = $derived(parse(text, { ...context, now: time() }))

  const by = () => (account()?.name ?? name.value).trim().slice(0, 40)
  const useName = () => (incognito.value = guest.user && name.value.trim() ? 'yes' : '')
  /** Someone with an account can still use another name. */
  function named(event: SubmitEvent) {
    event.preventDefault()
    useName()
    naming = false
    field?.focus()
  }

  function add(event?: SubmitEvent) {
    event?.preventDefault()
    if (!text.trim()) return field?.focus()
    // Such as a list that was pasted.
    const lines = linesOf(text)
    if (lines.length > 1 && lines.length <= 50 && lines.every((line) => line.length <= 500)) {
      const items = lines.map((content) => ({ id: newId(), content }))
      change(...items.map(({ id, content }): Change => ({ kind: 'add', id, at: Date.now(), guest_name: by(), input: { content, description: note.trim() } })))
      added = [...items, ...added]
      if (can.view) {
        markFresh(items.map(({ id }) => id))
        toast(`Added ${items.length} tasks`, { icon: 'plus' })
        reveal(items.at(-1)!.id)
      }
      text = note = ''
      ignored = []
      return field?.focus()
    }
    if (text.length > 500) return toast('That’s too long for a name, use the note instead', { error: true })
    const { due_date = null, due_time = null, recurrence = null, priority = 4, labels, section_id = null } = parsed
    const content = parsed.content || text.trim()
    const input: Input & { content: string } = { content, due_date, due_time, recurrence, priority, labels, description: note.trim() }
    if (section_id) input.section_id = section_id
    const twin = can.view && !note.trim() && !due_date && open.find((task) => same(task.content, content) && !task.due_date)
    if (twin) {
      toast(`“${short(content)}” is on the list already`)
      markFresh([twin.id])
      reveal(twin.id)
      text = ''
      ignored = []
      return field?.focus()
    }
    const id = newId()
    change({ kind: 'add', id, at: Date.now(), guest_name: by(), input })
    added = [{ id, content }, ...added]
    if (can.view) {
      const section = view!.sections.find(({ id }) => id === section_id)
      markFresh([id])
      toast(`Added “${short(content)}”${section ? ` to ${section.name}` : ''}`, { icon: 'plus' })
      reveal(id)
    }
    text = note = ''
    ignored = []
    field?.focus()
  }

  const reveal = (id: string) => tick().then(() => document.querySelector(`[data-task="${id}"]`)?.scrollIntoView({ block: 'center', behavior: prefersReducedMotion.current ? 'auto' : 'smooth' }))

  /** Two people often think of the same thing. */
  const same = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: 'base' }) === 0

  const short = (marked: string) => { const text = plainOf(marked); return text.length > 40 ? `${text.slice(0, 40)}…` : text }

  function toggle(task: GuestTask) {
    const { id, due_date, content } = task
    if (task.completed_at !== null) {
      const before = toRestore(task, (id) => view!.tasks.find((other) => other.id === id))
      change({ kind: 'reopen', id, due_date: null, by: by() })
      return toast(`“${short(content)}” is back on the list`, {
        undo: () => change(...before.map(({ id, due_date, completed_at }): Change => ({ kind: 'complete', id, at: completed_at!, due_date, again: true, by: by() }))),
      })
    }
    change({ kind: 'complete', id, at: Date.now(), due_date, by: by() })
    toast(`Checked off “${short(content)}”`, { icon: 'check', undo: () => change({ kind: 'reopen', id, due_date, by: by() }) })
  }

  async function remove(tasks: GuestTask[]) {
    const what = tasks.length === 1 ? quoted(plainOf(tasks[0].content)) : `all ${tasks.length} tasks that are checked off`
    if (!(await askFirst({ title: `Delete ${what}?`, text: `${tasks.length === 1 ? 'It goes' : 'They go'} away for everyone with this list.`, button: tasks.length === 1 ? 'Delete task' : 'Delete tasks', danger: true }))) return
    // Someone may have put one back on the list in the meantime.
    tasks = done.filter(({ id }) => tasks.some((task) => task.id === id))
    if (!tasks.length) return
    for (let at = 0; at < tasks.length; at += 500) change({ kind: 'clear', id: '', ids: tasks.slice(at, at + 500).map(({ id }) => id), by: by() })
    toast(tasks.length === 1 ? 'Task deleted' : `${tasks.length} tasks deleted`, { icon: 'check' })
  }

  // The password.

  let password = $state('')
  let problem = $state('')
  let busy = $state(false)
  async function enter(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    problem = ''
    try {
      await unlock(password)
    } catch (error) {
      problem = (error as Error).message
    }
    password = ''
    busy = false
  }
</script>

{#snippet who()}
  {#if naming}
    <!-- Going on without the button also counts, but not when the form goes away. -->
    <form class="who" onsubmit={named} onfocusout={(event) => { if (naming && !event.currentTarget.contains(event.relatedTarget as Node | null)) useName() }}>
      <input class="field" aria-label="Your name" placeholder={guest.user ? 'Another name' : 'Your name'} maxlength="40" autocomplete="given-name" bind:value={name.value} {@attach (element) => element.focus()} />
      <button class="btn">Done</button>
      {#if guest.user}<button type="button" class="btn mine" onclick={() => { incognito.value = ''; naming = false; field?.focus() }}>Use my account</button>{/if}
    </form>
  {:else}
    <button type="button" class="who small" title={account() ? 'You are signed in. Click to use another name.' : undefined} onclick={() => (naming = true)}>
      <Icon name="user" size={14} />{#if account()}<span class="truncate">{can.add ? 'Adding as' : 'You are'} <b>{account()!.name}</b>, with your account</span>{:else if name.value.trim()}<span class="truncate">{can.add ? 'Adding as' : 'You are'} <b>{name.value.trim()}</b></span>{:else}<span>Add your name</span>{/if}
    </button>
  {/if}
{/snippet}

{#if guest.status === 'gone'}
  {const typed = $derived(draft ? [[draft.input.content, draft.input.description].filter(Boolean).join('\n')] : [])}
  {const unsent = $derived([...typed, ...guest.waiting.flatMap((change) => (change.kind === 'add' || change.kind === 'edit' ? [[change.input.content, change.input.description].filter(Boolean).join('\n')] : []))].filter(Boolean))}
  <main class="message">
    <Mascot mood="puzzled" />
    <h1>This link doesn’t work anymore</h1>
    <p class="muted">It was turned off or has expired. Ask whoever shared it with you for a new one.</p>
    {#if unsent.length}
      <div class="unsent">
        <p>This wasn’t sent yet:</p>
        <ul>{#each unsent as line, i (i)}<li>{line}</li>{/each}</ul>
        <button type="button" class="btn" onclick={async () => { await copy(unsent.join('\n')); toast('Copied') }}>Copy</button>
      </div>
    {/if}
  </main>
{:else if guest.status === 'locked'}
  <main class="message">
    <span class="badge"><Icon name="lock" size={30} /></span>
    <h1>This link has a password</h1>
    <p class="muted">Whoever shared it with you can tell you what it is.</p>
    <form class="unlock" onsubmit={enter}>
      <input class="field" type="password" required maxlength="256" aria-label="Password" placeholder="Password" autocomplete="off" aria-invalid={!!problem} aria-describedby="problem" bind:value={password} {@attach (element) => element.focus()} />
      <button class="btn primary" disabled={busy}>Open</button>
      <p id="problem" class="problem small" role="alert">{problem}</p>
    </form>
  </main>
{:else if !view}
  <main class="message">
    {#if guest.online}<Loading />
    {:else}
      <Mascot mood="sleepy" />
      <h1>{guest.closed ? 'Taking a short break' : 'No connection'}</h1>
      <p class="muted">{guest.closed || 'This opens as soon as there is one.'}</p>
    {/if}
  </main>
{:else}
  <div class={['sheet', { box: !can.view, wide: can.view && wide.value }]} {...tintOf(view.look)}>
    {#if view.demo_until}<a class="demo small" href="/"><strong>Demo.</strong> Someone trying out Wobbo made this page. Don’t enter anything private.</a>{/if}
    {#if isDrawing(view.look?.header)}<div class="banner"><LookHeader look={view.look!} color={color(view.look!.tint ?? 'gray')} /></div>{/if}
    <header>
      {#if can.view}
        <button type="button" class="icon-btn fill" aria-pressed={!!wide.value} aria-label="Fill the screen" title={wide.value ? 'Make it smaller' : 'Fill the screen'} onclick={() => (wide.value = wide.value ? '' : 'yes')}><Icon name={wide.value ? 'shrink' : 'expand'} /></button>
      {/if}
      <h1>{#if view.look?.emoji}<span aria-hidden="true">{view.look.emoji}</span>{' '}{/if}{view.title}</h1>
      {#if can.view}
        <p class="muted small">
          {open.length ? `${open.length} to do` : 'All done'}{#if done.length}, {done.length} checked off{/if}
          {#if !can.add && !can.change && !can.complete && !can.clear} · <span class="tag">Look only</span>{/if}
        </p>
        {#if hint && explain}<p class="hint small">{hint}</p>{/if}
      {:else}
        <p class="muted">Leave something here to get it on the list.</p>
      {/if}
    </header>
    {#if !guest.online || slow}
      <p class="offline small" role="status" transition:fly={{ y: -8, duration: prefersReducedMotion.current ? 0 : 150 }}>
        <Icon name={guest.online ? 'upload' : 'offline'} size={15} />{guest.online ? 'Saving' : guest.closed ? 'Closed for maintenance' : 'No connection'}{#if guest.waiting.length}, {guest.waiting.length === 1 ? '1 change is' : `${guest.waiting.length} changes are`} waiting{/if}
      </p>
    {/if}

    {#if can.view}
      <main>
        <div class={['groups', { several: groups.length > 1 }]}>
        {#each groups as group (group.id)}
          <section>
            {#if group.name}<h2>{group.name}</h2>{/if}
            <ul>{#each group.tasks as task (task.id)}<Row {task} tasks={view.tasks} {can} today={view.today} ontoggle={toggle} onopen={show} />{/each}</ul>
          </section>
        {:else}
          <div class="empty"><Mascot mood="calm" size={104} /><p class="muted">{can.add ? 'Nothing on the list. Add something below.' : 'Nothing on the list right now.'}</p></div>
        {/each}
        </div>
        {#if done.length}
          <details open>
            <summary class="muted small"><Icon name="right" size={15} />Checked off{#if can.clear && done.length > 1}<button type="button" class="link small" onclick={(event) => { event.preventDefault(); remove(done) }}>Delete all</button>{/if}</summary>
            <ul>{#each done as task (task.id)}<Row {task} tasks={view.tasks} {can} today={view.today} ontoggle={toggle} onopen={show} ondelete={can.clear ? (task) => remove([task]) : undefined} />{/each}</ul>
          </details>
        {/if}
      </main>
      {#if can.add}
        <footer>
          {@render who()}
          <form class="add" onsubmit={add}>
            <div class="text"><TaskText bind:this={field} bind:value={text} bind:ignored {parsed} projectId={PROJECT} placeholder="Add something" onsubmit={add} /></div>
            <button class="plus" aria-label="Add"><Icon name="plus" size={24} /></button>
          </form>
        </footer>
      {:else if can.change || can.complete}
        {@render who()}
      {/if}
    {:else}
      <main>
        <form class="drop" onsubmit={add}>
          <div class="field text"><TaskText bind:this={field} bind:value={text} bind:ignored {parsed} projectId={PROJECT} subtask placeholder="What needs to be done?" onsubmit={add} /></div>
          <textarea class="field" rows="3" maxlength="5000" aria-label="Note" placeholder="More about it, if needed" bind:value={note}></textarea>
          {#if !guest.user}<label class="stack">Your name<input class="field" maxlength="40" autocomplete="given-name" placeholder="So they know who it’s from" bind:value={name.value} /></label>{/if}
          <button class="btn primary">Send</button>
        </form>
        {#if guest.user}{@render who()}{/if}
        {#if arrived.length}
          <div class="thanks" role="status">
            <p><Icon name="done" size={18} /><strong>{guest.waiting.length ? 'Will be sent' : 'Sent, thank you!'}</strong></p>
            <ul>{#each arrived as { id, content } (id)}<li class="muted" in:fly={{ y: -8, duration: prefersReducedMotion.current ? 0 : 150 }}>{content}</li>{/each}</ul>
          </div>
        {/if}
      </main>
    {/if}
    <!-- Without a referrer, as the address of this page is a secret. -->
    <p class="about muted small">Shared with <a href="https://wobbo.app/" target="_blank" rel="noopener noreferrer">Wobbo</a></p>
  </div>
  {#if shown}
    {#key shown.id}
      {#if can.change && (shown.completed_at === null || changed)}<Edit bind:changed bind:draft task={shown} sections={view.sections} look={view.look} today={view.today} onclose={close} onsave={(input) => change({ kind: 'edit', id: shown.id, input, by: by() })} />
      {:else}<Details task={shown} {view} ontoggle={toggle} onopen={show} onclose={close} />{/if}
    {/key}
  {/if}
  <AskDialog />
{/if}
{#if !dialogs.length}<Toasts raised={can.view && can.add} />{/if}

<style>
  :global(:root) { background: var(--bg-side); }
  .sheet { --pad: 20px; display: flex; flex-direction: column; max-width: 620px; min-height: 100dvh; margin: 0 auto; padding: 0 var(--pad); background: var(--bg); }
  .demo { margin: 0 calc(-1 * var(--pad)); padding: 9px var(--pad); background: color-mix(in srgb, var(--soon) 18%, var(--bg)); text-align: center; }
  .demo:hover { text-decoration: underline; }
  .banner { --header: 110px; margin: 0 calc(-1 * var(--pad)) -12px; overflow: hidden; }
  .fill { display: none; float: right; margin: 0 -8px 0 12px; }
  header { padding: 34px 0 16px; }
  h1 { font-size: 27px; overflow-wrap: anywhere; }
  header p { margin-top: 9px; }
  .tag { white-space: nowrap; }
  .hint { padding: 10px 13px; border-radius: 10px; background: var(--bg-hover); text-wrap: pretty; }
  /* Stays in view, as a shop is where you scroll. */
  .offline { position: sticky; top: calc(10px + env(safe-area-inset-top)); z-index: 2; display: flex; align-items: center; gap: 7px; width: fit-content; margin-bottom: 12px; padding: 5px 11px; border-radius: 99px; background: var(--bg-hover); }
  main { flex: 1; padding-bottom: 20px; }
  section + section { margin-top: 24px; }
  h2 { padding: 4px 0 7px; border-bottom: 1px solid var(--line); overflow-wrap: anywhere; }
  .unsent { margin-top: 18px; overflow-wrap: anywhere; }
  .unsent ul { margin: 6px 0 14px; padding: 0; list-style: none; white-space: pre-wrap; }
  .badge { display: grid; place-items: center; width: 68px; height: 68px; margin: 0 auto 8px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  .empty { padding: 60px 0; text-align: center; }
  .empty :global(.mascot) { margin: 0 auto 14px; }
  details { margin-top: 28px; }
  summary button { margin-left: auto; padding: 4px; }
  summary { display: flex; align-items: center; gap: 5px; padding: 6px 0; cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  summary :global(svg) { transition: transform 0.12s; }
  details[open] summary :global(svg) { transform: rotate(90deg); }

  /* Within reach of a thumb. */
  footer { position: sticky; bottom: 0; z-index: 2; margin: 0 -20px; padding: 20px 14px calc(14px + env(safe-area-inset-bottom)); background: linear-gradient(transparent, var(--bg) 18px); }
  .who { display: flex; align-items: center; gap: 6px; max-width: 100%; min-height: 30px; padding: 3px 10px; color: var(--muted); }
  .who .mine { flex: none; }
  form.who { flex-wrap: wrap; padding: 3px 0 7px; }
  form.who .field { flex: 1; width: 0; min-width: 130px; }
  .who b { color: var(--text); font-weight: 600; }
  .add { display: flex; align-items: flex-end; gap: 8px; padding: 6px 6px 6px 16px; border: 1px solid var(--line); border-radius: 26px; background: var(--bg-raised); box-shadow: 0 3px 16px rgb(20 40 32 / 0.1); }
  .add:focus-within { border-color: var(--accent); }
  .add .text { flex: 1; min-width: 0; padding: 8px 0; font-size: 16px; }
  .plus { display: grid; place-items: center; flex: none; width: 40px; height: 40px; border-radius: 50%; background: var(--accent); color: var(--on-accent); }

  .box { justify-content: center; }
  .box header { padding-top: 40px; }
  .box main { flex: none; }
  .drop { display: grid; gap: 12px; }
  .drop .field { padding: 12px 14px; font-size: 16px; border-radius: 10px; }
  .drop .field:focus-within { outline: 2px solid var(--accent); outline-offset: -1px; }
  .drop textarea { resize: vertical; }
  .drop .btn { padding: 12px; font-size: 16px; border-radius: 10px; }
  .thanks { margin-top: 24px; padding: 14px 16px; border-radius: 12px; background: var(--accent-soft); }
  .thanks p { display: flex; align-items: center; gap: 8px; }
  .thanks p :global(svg) { color: var(--accent); }
  .thanks li { padding: 3px 0 0 26px; overflow-wrap: anywhere; }

  .message { display: grid; align-content: center; justify-items: center; gap: 7px; min-height: 90dvh; padding: 20px; text-align: center; }
  .message h1 { font-size: 21px; }
  .message p { max-width: 340px; text-wrap: balance; }
  .unlock { display: grid; grid-template-columns: 1fr auto; gap: 8px; width: min(320px, 100%); margin-top: 14px; }
  .unlock .problem { grid-column: 1 / -1; min-height: 20px; color: var(--danger); }
  .about { padding: 22px 0 14px; text-align: center; }
  .about a { color: inherit; text-decoration: underline; text-decoration-color: var(--line); text-underline-offset: 3px; }
  .about a:hover { color: var(--text); text-decoration-color: currentcolor; }
  footer + .about { padding: 6px 0 10px; }
  @media (min-width: 700px) {
    .sheet { min-height: calc(100dvh - 72px); --pad: 34px; margin: 36px auto; border: 1px solid var(--line); border-radius: 18px; }
    .sheet.box { min-height: 0; margin-top: 9dvh; }
    /* Whatever is at the top. */
    .demo, .banner { border-radius: 17px 17px 0 0; }
    .demo + .banner { border-radius: 0; }
    footer { margin: 0 -14px; }
  }
  @media (min-width: 900px) {
    .fill { display: grid; }
    .wide { --pad: clamp(40px, 5vw, 96px); max-width: none; min-height: 100dvh; margin: 0; border: 0; border-radius: 0; }
    .wide .banner { --header: clamp(130px, 11vw, 230px); }
    .wide :is(.demo, .banner) { border-radius: 0; }
    .wide h1 { font-size: 34px; }
    /* Sections side by side, or one long list in columns. */
    .wide .several { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 30px 52px; align-items: start; }
    .wide section + section { margin-top: 0; }
    .wide .groups:not(.several) ul, .wide details ul { columns: 360px; column-gap: 52px; }
    .wide main :global(li) { break-inside: avoid; }
    .wide main :global(li ul) { columns: auto; }
    .wide footer { width: min(720px, 100%); margin: 0 auto; }
  }
</style>
