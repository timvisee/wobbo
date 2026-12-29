<script lang="ts">
  import { tick } from 'svelte'
  import { ApiError, api } from '../lib/api'
  import { format, formatTime } from '../lib/dates'
  import Icon from '../ui/Icon.svelte'
  import { type WallTask, type WallView, columns, coming, groups, isDark, late, momentIn } from './wall'

  const token = location.pathname.split('/')[2] ?? ''
  const base = `/wall/${encodeURIComponent(token)}`

  let view = $state.raw<WallView | null>(null)
  let closed = $state(false)
  let gone = $state(false)
  let online = $state(true)
  let now = $state(Date.now())

  // Loading. Events tell about changes right away. Asking every minute as well
  // notices when the connection silently broke, which wifi tends to do.

  let events: EventSource | undefined
  function show(next: WallView) {
    // After an update of the server, get the new page as well.
    if (view && next.version !== view.version) return location.reload()
    view = next
    online = true
    closed = false
    gone = false
  }
  async function load() {
    try {
      show(await api<WallView>('GET', base, undefined, undefined, 10_000))
      listen()
    } catch (error) {
      // Keep trying, as it could be turned on again.
      if (error instanceof ApiError && error.status === 404) gone = true
      closed = error instanceof ApiError && error.status === 503
      online = false
      events?.close()
      events = undefined
    }
  }
  function listen() {
    if (events && events.readyState !== EventSource.CLOSED) return
    events = new EventSource(`/api${base}/events`)
    events.onmessage = ({ data }) => show(JSON.parse(data))
    events.addEventListener('ended', () => void load())
    events.onerror = () => {
      events?.close()
      events = undefined
      // Not right away, in case events never work but the rest does.
      setTimeout(() => void load(), 2000)
    }
  }
  void load()
  setInterval(() => void load(), 60_000)
  setInterval(() => { if (!online) void load() }, 7_000)
  setInterval(() => (now = Date.now()), 1000)
  addEventListener('online', () => void load())

  // Keep the screen on. Browsers only allow this with HTTPS.

  let lock: WakeLockSentinel | undefined
  async function stayAwake() {
    if (document.hidden || (lock && !lock.released)) return
    lock = await navigator.wakeLock?.request('screen').catch(() => undefined)
  }
  document.addEventListener('visibilitychange', () => {
    void stayAwake()
    if (!document.hidden) void load()
  })
  // Some only after a touch.
  addEventListener('pointerdown', () => void stayAwake())
  void stayAwake()

  const at = $derived(momentIn(view?.timezone ?? '', now))
  // The same until the next minute or day.
  const today = $derived(at.date)
  const minute = $derived(at.hour * 60 + at.minute)
  const time = $derived(formatTime(`${Math.floor(minute / 60)}:${minute % 60}`, hour12(view?.clock)))
  const dark = $derived(isDark(view?.theme ?? 'auto', Math.floor(minute / 60)))
  const night = $derived(dark && (minute >= 23 * 60 || minute < 6 * 60))
  function hour12(clock: WallView['clock'] = 'auto') {
    return clock === 'auto' ? undefined : clock === '12'
  }

  const people = $derived(view ? columns(view, today) : [])
  const days = $derived(view ? coming(view, today) : [])
  const all = $derived(view ? groups(view) : [])
  const colorOf = (task: WallTask) => all.find((group) => group.has(task))?.color
  /** Who it's for, when the columns don't say so. */
  const who = ({ person }: WallTask) => (view && view.group_by !== 'person' && view.people.length > 1 && person !== null ? view.people[person] : '')

  // Moves everything a little now and then, so nothing burns in.
  const shift = $derived([[0, 0], [4, 2], [6, 6], [2, 8], [-3, 6], [-6, 2], [-5, -3], [-1, -6]][Math.floor(minute / 3) % 8])

  $effect(() => {
    const root = document.documentElement
    root.dataset.theme = dark ? 'dark' : 'light'
    if (view?.accent) root.dataset.accent = view.accent
  })

  /** Makes the text smaller when the lists don't fit. Hides what still doesn't, and
   *  says how much that is. They all get the same size, as they are next to each other. */
  function fit(area: HTMLElement) {
    const measure = async () => {
      await tick()
      const lists = [...area.querySelectorAll('ul')]
      for (const item of area.querySelectorAll<HTMLElement>('[data-item]')) item.hidden = false
      for (const more of area.querySelectorAll<HTMLElement>('[data-more]')) more.hidden = true
      const fits = (list: HTMLElement) => getComputedStyle(list).overflowY !== 'hidden' || list.scrollHeight <= list.clientHeight + 1
      for (const size of [1, 0.88, 0.76, 0.68]) {
        area.style.setProperty('--size', `${size}`)
        if (lists.every(fits)) return
      }
      for (const list of lists) {
        if (fits(list)) continue
        const items = [...list.querySelectorAll<HTMLElement>('[data-item]')]
        const more = list.querySelector<HTMLElement>('[data-more]')!
        more.hidden = false
        let left = items.length
        while (left > 0 && !fits(list)) items[--left].hidden = true
        more.textContent = `${items.length - left} more`
      }
    }
    const resized = new ResizeObserver(() => void measure())
    resized.observe(area)
    const changed = new MutationObserver((changes) => {
      if (changes.some(({ target }) => !(target as Element).closest?.('[data-more]'))) void measure()
    })
    changed.observe(area, { childList: true, subtree: true, characterData: true })
    void measure()
    void document.fonts?.ready.then(measure)
    return () => {
      resized.disconnect()
      changed.disconnect()
    }
  }
</script>

{#snippet item(task: WallTask, kind: 'overdue' | 'today' | 'done')}
  <li data-item class={kind}>
    <span class="mark" style:--color={task.priority < 4 ? `var(--p${task.priority})` : 'var(--p4)'}>{#if kind === 'done'}<Icon name="check" size={14} />{/if}</span>
    <span class="what"><span class="content">{task.content}</span>
      {#if kind === 'overdue'}<span class="when">{late(task.due_date, today)}</span>
      {:else if kind === 'today' && task.due_time}<span class="when">{formatTime(task.due_time, hour12(view?.clock))}</span>{/if}
      {#if who(task)}<span class="who">{who(task)}</span>{/if}
    </span>
  </li>
{/snippet}

{#if gone && !view}
  <main class="message"><h1>This display doesn’t exist</h1><p class="muted">It may have been removed. Create a new one in the settings, under Your data.</p></main>
{:else if gone}
  <main class="message"><h1>{time}</h1><p class="muted">This display was removed in the settings.</p></main>
{:else if !view}
  <main class="message"><p class="muted">{online ? 'Loading…' : 'Waiting for a connection…'}</p></main>
{:else}
  <div class={['wall', { night }]} style:translate="{shift[0]}px {shift[1]}px">
    <header>
      <time class="clock">{time}</time>
      <div class="date">
        <strong>{format(today, { weekday: 'long' })}</strong>
        <span class="muted">{format(today, { day: 'numeric', month: 'long' })}</span>
      </div>
      {#if view.only.length && view.group_by !== 'label'}<p class="only muted">{view.only.map((label) => `@${label}`).join(' ')}</p>{/if}
      {#if !online}<p class="offline" role="status"><Icon name="offline" size={18} />{closed ? 'Paused for maintenance' : 'No connection'}</p>{/if}
    </header>
    <main class="people" style:--count={people.length} {@attach fit}>
      {#each people as { key, name, color, sign, overdue, today, done } (key)}
        <section style:--person={color}>
          <h2>{#if sign}<span class="avatar" aria-hidden="true">{sign}</span>{/if}<span class="truncate">{name}</span>
            {#if overdue.length + today.length}<span class="count">{overdue.length + today.length}</span>{/if}</h2>
          <ul>
            {#each overdue as task (task.id)}{@render item(task, 'overdue')}{/each}
            {#each today as task (task.id)}{@render item(task, 'today')}{/each}
            {#if !overdue.length && !today.length}<li class="free"><Icon name={done.length ? 'done' : 'sun'} size={22} />{done.length ? 'All done' : 'Nothing today'}</li>{/if}
            {#each done as task (task.id)}{@render item(task, 'done')}{/each}
            <li class="more" data-more hidden></li>
          </ul>
        </section>
      {/each}
    </main>
    {#if days.length}
      <footer {@attach fit}>
        {#each days.slice(0, 5) as { date, tasks } (date)}
          <section>
            <h3>{format(date, { weekday: 'long' })}<span class="muted">{format(date, { day: 'numeric' })}</span></h3>
            <ul>
              {#each tasks as task (task.id)}<li data-item><span class="dot" style:background={colorOf(task)}></span><span class="truncate">{task.content}</span></li>{/each}
              <li class="more" data-more hidden></li>
            </ul>
          </section>
        {/each}
      </footer>
    {/if}
  </div>
{/if}

<style>
  /* Everything grows along with the screen. */
  :global(:root) { font-size: clamp(13px, min(1.75vw, 2.9vh), 44px); background: var(--bg-side); transition: background 1s; }
  :global(body) { overflow: hidden; cursor: default; }
  .wall { display: grid; grid-template-rows: auto 1fr auto; gap: 1.1rem; height: 100dvh; padding: 1.3rem 1.6rem 1.4rem; transition: opacity 1s; }
  .night { opacity: 0.6; }
  header { display: flex; align-items: center; gap: 1.6rem; }
  .clock { font-size: 5.2rem; font-weight: 300; line-height: 0.95; letter-spacing: -0.03em; font-variant-numeric: tabular-nums; }
  .date { display: grid; font-size: 1.55rem; line-height: 1.25; }
  .date strong { font-weight: 600; }
  .only { max-width: 40%; font-size: 1.15rem; overflow-wrap: anywhere; }
  .offline { display: flex; align-items: center; gap: 0.5rem; margin-left: auto; padding: 0.35rem 0.9rem; border-radius: 99px; background: var(--bg-hover); font-size: 0.95rem; }

  .people { display: grid; grid-template-columns: repeat(var(--count), minmax(0, 1fr)); gap: 1rem; min-height: 0; }
  .people section { display: flex; flex-direction: column; min-height: 0; padding: 1rem 1.1rem 0.8rem; border-radius: 1rem; border-top: 0.3rem solid var(--person); background: var(--bg-raised); box-shadow: 0 1px 4px rgb(0 0 0 / 0.07); }
  h2 { display: flex; align-items: center; gap: 0.6rem; margin-bottom: 0.5rem; font-size: 1.45rem; }
  .avatar { display: grid; place-items: center; flex: none; width: 2.1rem; height: 2.1rem; border-radius: 50%; background: var(--person); color: #fff; font-size: 1.15rem; }
  .count { margin-left: auto; color: var(--muted); font-weight: 400; font-variant-numeric: tabular-nums; }
  .people ul { flex: 1; min-height: 0; overflow: hidden; }
  /* Uses the width when there is a single list. */
  .people section:only-child ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(19rem, 100%), 1fr)); align-content: start; column-gap: 1.6rem; }
  .people li { display: flex; align-items: flex-start; gap: 0.65rem; padding: calc(0.42rem * var(--size, 1)) 0; font-size: calc(1.3rem * var(--size, 1)); line-height: 1.3; }
  li[hidden] { display: none !important; }
  .mark { display: grid; place-items: center; flex: none; width: 1.15rem; height: 1.15rem; margin-top: calc(0.845rem * var(--size, 1) - 0.575rem); border: 0.13rem solid var(--color); border-radius: 50%; }
  .what { min-width: 0; overflow-wrap: anywhere; }
  .content { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
  .when { font-size: calc(1rem * var(--size, 1)); color: var(--muted); }
  .who { font-size: calc(1rem * var(--size, 1)); color: var(--muted); }
  .when + .who::before { content: '· '; }
  .today .when { color: var(--accent); font-weight: 600; }
  .overdue .when { color: var(--danger); }
  .done { color: var(--muted); }
  .done .content { text-decoration: line-through; }
  .done .mark { border-color: var(--person); background: var(--person); color: #fff; }
  .done .mark :global(svg) { width: 0.8rem; height: 0.8rem; }
  .people .free { align-items: center; color: var(--muted); }
  .free :global(svg) { width: 1.6rem; height: 1.6rem; color: var(--person); }
  .people .more, .more { color: var(--muted); font-size: 1rem; }

  footer { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); gap: 1.4rem; padding: 0 0.3rem; }
  footer ul { height: 4.6rem; overflow: hidden; }
  h3 { display: flex; gap: 0.5rem; margin: 0 0 0.25rem; padding: 0 0 0.2rem; border-bottom: 1px solid var(--line); font-size: 1.05rem; }
  h3 .muted { font-weight: 400; }
  footer li { display: flex; align-items: center; gap: 0.5rem; font-size: calc(1.05rem * var(--size, 1)); line-height: 1.45; }
  .dot { width: 0.6rem; height: 0.6rem; }
  footer .more { line-height: 1.3; }

  .message { display: grid; place-content: center; gap: 0.5rem; height: 100dvh; padding: 2rem; text-align: center; font-size: 1.2rem; }
  .message h1 { font-size: 2.2rem; }

  @media (orientation: portrait) {
    :global(:root) { font-size: clamp(14px, min(2.9vw, 1.85vh), 44px); }
    .people { grid-template-columns: repeat(min(var(--count), 2), minmax(0, 1fr)); grid-auto-rows: minmax(0, 1fr); }
    footer { grid-auto-flow: row; grid-template-columns: repeat(3, minmax(0, 1fr)); }
    footer section:nth-child(n + 4) { display: none; }
  }
  /* On a phone, everything is there when scrolling. */
  @media (max-width: 600px) {
    :global(:root) { font-size: 15px; }
    :global(body) { overflow: auto; }
    .wall { height: auto; min-height: 100dvh; grid-template-rows: auto; align-content: start; padding: 1.2rem 1rem 2rem; }
    .clock { font-size: 4.2rem; }
    header { flex-wrap: wrap; gap: 0.6rem 1.1rem; }
    .people, footer { grid-template-columns: minmax(0, 1fr); grid-auto-rows: auto; }
    footer section:nth-child(n + 4) { display: block; }
    footer { gap: 1rem; }
    .people ul, footer ul { height: auto; overflow: visible; }
    .offline { margin: 0; }
  }
</style>
