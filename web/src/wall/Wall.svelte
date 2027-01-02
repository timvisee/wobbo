<script lang="ts">
  import { tick } from 'svelte'
  import { ApiError, api } from '../lib/api'
  import { addDays, format, formatTime } from '../lib/dates'
  import Icon from '../ui/Icon.svelte'
  import { type WallTask, type WallView, columns, coming, groups, isDark, late, momentIn, splitTime, width } from './wall'
  import Loading from '../ui/Loading.svelte'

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
  let failures = 0
  function show(next: WallView) {
    // After an update of the server, get the new page as well. Tries again while that isn't there.
    if (view && next.version !== view.version) void refresh()
    view = { ...next, version: view?.version ?? next.version }
    online = true
    closed = false
    gone = false
  }
  let refreshing = false
  /** Nobody is there to press a button. Looks first whether the page loads, as the server can be restarting. */
  async function refresh() {
    if (refreshing) return
    refreshing = true
    const there = await fetch(location.href, { cache: 'no-store', signal: AbortSignal.timeout(10_000) }).then(async (response) => response.ok && (await response.text()).includes('/assets/')).catch(() => false)
    if (there) location.reload()
    else refreshing = false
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
    events.onmessage = ({ data }) => {
      failures = 0
      show(JSON.parse(data))
    }
    events.addEventListener('ended', () => void load())
    events.onerror = () => {
      events?.close()
      events = undefined
      // Longer each time, in case events never work but the rest does.
      setTimeout(() => void load(), Math.min(2000 * 2 ** failures++, 60_000))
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
  addEventListener('click', () => void stayAwake())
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
  const left = $derived(people.reduce((sum, { overdue, today }) => sum + overdue.length + today.length, 0))
  const isToday = (at: number) => momentIn(view!.timezone, at).date === today
  const repeated = $derived(view?.tasks.filter((task) => task.recurrence && !task.completed_at && task.last_done_at && isToday(task.last_done_at)).length ?? 0)
  const finished = $derived(new Set(people.flatMap(({ done }) => done.map(({ id }) => id))).size + repeated)
  const fr = (sizes: number[]) => sizes.map((size) => `minmax(0, ${size.toFixed(2)}fr)`).join(' ')
  const days = $derived(view ? coming(view, today) : [])
  const all = $derived(view ? groups(view) : [])
  const colorOf = (task: WallTask) => all.find((group) => group.has(task))?.color
  /** Who it's for, when the columns don't say so. */
  const who = ({ person }: WallTask) => (view && view.group_by !== 'person' && view.people.length > 1 && person !== null ? view.people[person] : '')

  // Moves everything a little now and then, so nothing burns in.
  const shift = $derived([[0, 0], [4, 2], [6, 6], [2, 8], [-3, 6], [-6, 2], [-5, -3], [-1, -6]][Math.floor(minute / 3) % 8])
  const moved = $derived(`${shift[0]}px ${shift[1]}px`)

  $effect(() => {
    const root = document.documentElement
    root.dataset.theme = dark ? 'dark' : 'light'
    if (view?.accent) root.dataset.accent = view.accent
  })

  /** Picks the largest text that fits, as it's read from across the room. What is done goes
   *  first when there is little space. Then hides what still doesn't fit, and says how much
   *  that is. All lists get the same size, as they are next to each other. */
  function fit(area: HTMLElement, sizes: number[]) {
    const measure = async () => {
      await tick()
      const lists = [...area.querySelectorAll('ul')]
      const all = [...area.querySelectorAll<HTMLElement>('[data-item]')]
      const show = (withDone: boolean) => {
        for (const item of all) item.hidden = !withDone && item.classList.contains('done')
        for (const list of lists) {
          const count = withDone ? 0 : list.querySelectorAll('.done').length
          say(list, 0, count)
        }
      }
      const say = (list: HTMLElement, more: number, done: number) => {
        const line = list.querySelector<HTMLElement>('[data-more]')!
        line.hidden = !more && !done
        line.textContent = [more && `${more} more`, done && `${done} done`].filter(Boolean).join(' · ')
      }
      const fits = (list: HTMLElement) => getComputedStyle(list).overflowY !== 'hidden' || list.scrollHeight <= list.clientHeight + 1
      const works = (size: number, withDone: boolean) => {
        area.style.setProperty('--size', `${size}`)
        show(withDone)
        return lists.every(fits)
      }
      // Larger only when short names still fit on a line.
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
      const narrowest = Math.min(...lists.map((list) => list.clientWidth)) / rem
      const scrolls = getComputedStyle(lists[0]).overflowY !== 'hidden'
      const possible = sizes.filter((size) => size <= 1 || (narrowest >= 10 * size && !scrolls))
      for (const size of possible) if (size >= 1 && works(size, true)) return
      for (const size of possible) if (size <= 1 && works(size, false)) return
      for (const list of lists) {
        if (fits(list)) continue
        const items = [...list.querySelectorAll<HTMLElement>('[data-item]:not(.done)')]
        const done = list.querySelectorAll('.done').length
        let left = items.length
        say(list, 1, done)
        // By halves, as there can be hundreds and each try takes a while on a slow tablet.
        for (let high = items.length, low = (left = 0); low < high; ) {
          const middle = Math.ceil((low + high) / 2)
          for (const [i, item] of items.entries()) item.hidden = i >= middle
          if (fits(list)) left = low = middle
          else high = middle - 1
        }
        for (const [i, item] of items.entries()) item.hidden = i >= left
        say(list, items.length - left, done)
      }
    }
    const resized = new ResizeObserver(() => void measure())
    resized.observe(area)
    const changed = new MutationObserver((changes) => {
      if (changes.some(({ target }) => !(target instanceof Element ? target : target.parentElement)?.closest('[data-more]'))) void measure()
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
    <span class="what">{#if kind === 'done'}<span class="visually-hidden">Done:</span>{/if}<span class="content">{task.content}</span>
      {#if kind === 'overdue'}<span class="when">{late(task.due_date, today)}</span>
      {:else if kind === 'today' && task.due_time}<span class="when">{formatTime(task.due_time, hour12(view?.clock))}</span>{/if}
      {#if who(task)}<span class="who">{who(task)}</span>{/if}
    </span>
  </li>
{/snippet}

{#if gone && !view}
  <main class="message" style:translate={moved}><h1>This display doesn’t exist</h1><p class="muted">It may have been deleted. Create a new one in the settings, under Your data.</p></main>
{:else if gone}
  <main class="message" style:translate={moved}><h1>{time}</h1><p class="muted">This display was deleted in the settings.</p></main>
{:else if !view}
  <main class="message" style:translate={moved}><Loading text={online ? 'Loading…' : 'Waiting for a connection…'} /></main>
{:else}
  <div class={['wall', { night }]} style:translate={moved}>
    <header>
      <h1 class="visually-hidden">Wall display</h1>
      <time class="clock">{splitTime(time)[0]}{#if splitTime(time)[1]}<small>{splitTime(time)[1]}</small>{/if}</time>
      <div class="date">
        <strong>{format(today, { weekday: 'long' })}</strong>
        <span class="muted">{format(today, { day: 'numeric', month: 'long' })}</span>
      </div>
      {#if view.only.length && view.group_by !== 'label'}<p class="only muted">{view.only.map((label) => `@${label}`).join(' ')}</p>{/if}
      {#if !online}<p class="offline" role="status"><Icon name="offline" size={18} />{closed ? 'Paused for maintenance' : 'No connection'}</p>{/if}
      {#if view.demo_until}<a class="demo" href="/">Demo</a>{/if}
      <img class="app" src="/icon.svg" alt="" />
    </header>
    {#if !left}
      <main class="calm">
        <Icon name={finished ? 'done' : 'sun'} size={24} />
        <h1>{finished ? 'All done for today' : 'Nothing to do today'}</h1>
        {#if finished}<p class="muted">{finished === 1 ? '1 task is' : `${finished} tasks are`} checked off</p>{/if}
      </main>
    {:else}
    <main class={['people', { many: people.length > 4 }]} style:--columns={fr(people.map(width))} {@attach (area) => fit(area, [1.7, 1.35, 1.15, 1, 0.88, 0.76, 0.68])}>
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
    {/if}
    {#if days.length}
      <footer {@attach (area) => fit(area, [1, 0.9])}>
        {#each days.slice(0, 5) as { date, tasks } (date)}
          <section>
            <h3>{date === addDays(today, 1) ? 'Tomorrow' : format(date, { weekday: 'long' })}<span class="muted">{format(date, { day: 'numeric' })}</span></h3>
            <ul class={{ single: tasks.length === 1 }}>
              {#each tasks as task (task.id)}<li data-item><span class="dot" style:background={colorOf(task)}></span><span class="content">{task.content}</span></li>{/each}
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
  .clock { font-size: 5.2rem; font-weight: 300; line-height: 0.95; letter-spacing: -0.03em; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .clock small { margin-left: 0.18em; font-size: 0.4em; letter-spacing: 0; color: var(--muted); }
  .date { display: grid; white-space: nowrap; font-size: 1.55rem; line-height: 1.25; }
  .date strong { font-weight: 600; }
  .only { max-width: 40%; font-size: 1.15rem; overflow-wrap: anywhere; }
  /* Just enough to tell what this is, without asking for attention. */
  .demo { margin-left: auto; padding: 0.35rem 0.9rem; border-radius: 99px; background: color-mix(in srgb, var(--soon) 22%, transparent); font-size: 0.95rem; }
  .demo ~ .app { margin-left: 0; }
  .app { align-self: flex-start; width: 2.3rem; height: 2.3rem; margin-left: auto; opacity: 0.35; filter: grayscale(1); }
  .offline + .app { margin-left: 0; }
  .offline { display: flex; align-items: center; gap: 0.5rem; margin-left: auto; padding: 0.35rem 0.9rem; border-radius: 99px; background: var(--bg-hover); font-size: 0.95rem; }

  .people { display: grid; grid-template-columns: var(--columns); grid-template-rows: minmax(0, 1fr); align-items: start; gap: 1rem; min-height: 0; }
  .people section { container-type: inline-size; display: flex; flex-direction: column; min-height: 0; max-height: 100%; padding: 1rem 1.1rem 0.8rem; border-radius: 1rem; border-top: 0.3rem solid var(--person); background: var(--bg-raised); box-shadow: 0 1px 4px rgb(0 0 0 / 0.07); }
  h2 { display: flex; align-items: center; gap: 0.6rem; margin-bottom: 0.5rem; font-size: 1.45rem; }
  .avatar { display: grid; place-items: center; flex: none; width: 2.1rem; height: 2.1rem; border-radius: 50%; background: var(--person); color: #fff; font-size: 1.15rem; }
  /* Dark enough for white on it. */
  .avatar { background: oklch(from var(--person) min(l, 0.55) c h); }
  .count { margin-left: auto; color: var(--muted); font-weight: 400; font-variant-numeric: tabular-nums; }
  .people.many { gap: 0.7rem; }
  .people.many section { padding: 0.8rem 0.75rem 0.7rem; }
  .people.many li { gap: 0.45rem; }
  /* A name says more than its size. */
  @container (max-width: 13.5rem) {
    h2 { gap: 0.4rem; font-size: 1.25rem; }
    .avatar { width: 1.7rem; height: 1.7rem; font-size: 1rem; }
    .count { font-size: 1.1rem; }
  }
  @container (max-width: 9.5rem) {
    h2 { font-size: 1.1rem; }
    .avatar { width: 1.5rem; height: 1.5rem; }
  }
  @container (max-width: 7.2rem) {
    .avatar { display: none; }
  }
  .people ul { min-height: 0; overflow: hidden; }
  /* Uses the width when there is a single list. */
  .people section:only-child ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(calc(19rem * var(--size, 1)), 100%), 1fr)); align-content: start; column-gap: 1.6rem; }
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
  .people .done { color: var(--muted); }
  .done .content { text-decoration: line-through; }
  .done .mark { border-color: var(--person); background-color: var(--person); background-color: oklch(from var(--person) min(l, 0.55) c h); color: #fff; }
  .done .mark :global(svg) { width: 0.8rem; height: 0.8rem; }
  .calm { display: grid; align-content: center; justify-items: center; gap: 0.6rem; min-height: 0; text-align: center; font-size: 1.4rem; }
  .calm h1 { font-size: 2.6rem; font-weight: 600; }
  .calm :global(svg) { width: 7rem; height: 7rem; color: var(--accent); stroke-width: 1.2; }
  .people .free { align-items: center; color: var(--muted); }
  .free :global(svg) { width: calc(1.6rem * var(--size, 1)); height: calc(1.6rem * var(--size, 1)); color: var(--person); }
  .people .more, .more { color: var(--muted); font-size: 1rem; }

  footer { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); gap: 1.4rem; padding: 0 0.3rem; }
  footer ul { max-height: 4.7rem; overflow: hidden; }
  h3 { display: flex; gap: 0.5rem; margin: 0 0 0.25rem; padding: 0 0 0.2rem; border-bottom: 1px solid var(--line); font-size: 1.05rem; }
  h3 .muted { font-weight: 400; }
  footer li { display: flex; align-items: flex-start; gap: 0.5rem; font-size: calc(1.05rem * var(--size, 1)); line-height: 1.45; }
  footer .content { min-width: 0; -webkit-line-clamp: 1; line-clamp: 1; overflow-wrap: anywhere; word-break: break-all; }
  footer .single .content { -webkit-line-clamp: 2; line-clamp: 2; word-break: normal; }
  .dot { width: 0.6rem; height: 0.6rem; margin-top: 0.45rem; }
  footer .more { line-height: 1.3; }

  .message { display: grid; place-content: center; gap: 0.5rem; height: 100dvh; padding: 2rem; text-align: center; font-size: 1.2rem; }
  .message h1 { font-size: 2.2rem; }

  @media (orientation: portrait) {
    :global(:root) { font-size: clamp(14px, min(2.9vw, 1.85vh), 44px); }
    .people { grid-template-columns: repeat(2, minmax(0, 1fr)); grid-template-rows: none; grid-auto-rows: minmax(0, max-content); align-content: start; }
    .people section:last-child:nth-child(odd) { grid-column: 1 / -1; }
    .people section:last-child:nth-child(odd) ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(calc(19rem * var(--size, 1)), 100%), 1fr)); align-content: start; column-gap: 1.6rem; }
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
    /* The date needs the space. */
    .app { display: none; }
    .people, footer { grid-template-columns: minmax(0, 1fr); grid-template-rows: none; grid-auto-rows: auto; }
    .people section { max-height: none; }
    .calm { padding: 3rem 0; }
    footer section:nth-child(n + 4) { display: block; }
    footer { gap: 1rem; }
    .people ul, footer ul { max-height: none; overflow: visible; }
    .offline { margin: 0; }
  }
</style>
