<script lang="ts">
  // Go through what is due one task at a time, to end up with a day that fits.
  import { nameOf } from '../lib/prose'
  import { tick, untrack } from 'svelte'
  import { cubicOut } from 'svelte/easing'
  import { describeRipeness } from '../lib/chores'
  import { addDays, describeRule, format, formatDate, formatTime, localDate } from '../lib/dates'
  import { isLost, toContent } from '../lib/focus'
  import { describeDay, isSuggestion, usualPace } from '../lib/plan'
  import { candidates, choose, chosen, completeNow, finishPlan, finishWhenDone, goBack, letGo, myDay, openPlan, planAgain, progress, saveOrder, skipTo } from '../lib/plan.svelte'
  import { go, openTask } from '../lib/router.svelte'
  import { hint as shortcut, isOff, lettersWork } from '../lib/shortcuts.svelte'
  import { isShared, membersOf, project, schedule, store, subtasksOf, task as findTask } from '../lib/store.svelte'
  import { connection, load } from '../lib/sync.svelte'
  import { color, labelColor, PRIORITY_NAMES, priorityColor } from '../lib/theme.svelte'
  import { swipes, type Swipe } from '../lib/touch'
  import { announce } from '../lib/toasts.svelte'
  import type { Schedule } from '../lib/types'
  import AddTask from '../ui/AddTask.svelte'
  import DatePicker from '../ui/DatePicker.svelte'
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import Landscape, { inkOf, lightAt } from '../ui/Landscape.svelte'
  import Weather from '../ui/Weather.svelte'
  import { seasonAt } from '../lib/season'
  import Linkify from '../ui/Linkify.svelte'
  import Popover from '../ui/Popover.svelte'
  import TaskList from '../ui/TaskList.svelte'

  $effect.pre(openPlan)
  $effect(finishWhenDone)

  const hourNow = () => new Date().getHours() + new Date().getMinutes() / 60
  let hour = $state(hourNow())
  $effect(() => {
    const timer = setInterval(() => (hour = hourNow()), 60_000)
    return () => clearInterval(timer)
  })
  const season = $derived((void hour, seasonAt(new Date())))
  const greeting = $derived(hour < 5 ? 'Still up' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening')

  const { today } = $derived(store)
  const { current, next, number, total, canGoBack } = $derived(progress())
  const task = $derived(current?.task)
  const suggestion = $derived(!!current && isSuggestion(current.reason))
  const skip = $derived(task ? skipTo(task) : null)

  // How full the day is.
  let completed = $state.raw<string[]>([])
  $effect(() => {
    void number
    // And once the server knows about it.
    void connection.loads
    // The pace looks back eight weeks, and this loads again after every choice.
    load<{ recent: { at: number }[] }>('/stats?days=70').then((stats) => (completed = (stats?.recent ?? []).map(({ at }) => localDate(at)))).catch(() => {})
  })
  const planned = $derived(chosen().length)
  const done = $derived(completed.filter((day) => day === today).length)
  const pace = $derived(usualPace(completed, today))
  const fullness = $derived(describeDay(planned, done, pace))
  const dots = $derived(Math.min(24, Math.max(planned + done, pace?.count ?? 0)))

  const why = $derived.by(() => {
    if (!current) return ''
    const { due_date } = current.task
    if (current.reason === 'overdue') return `Was due ${formatDate(due_date!, today).replace('Yesterday', 'yesterday')}`
    if (current.reason === 'today') return 'Due today'
    if (current.reason === 'good') return describeRipeness(current.task, today)
    return due_date ? `Coming up ${formatDate(due_date, today).replace('Tomorrow', 'tomorrow')}` : 'Important, without a date'
  })
  const others = $derived(task && isShared(task.project_id) ? membersOf(task.project_id).filter(({ id }) => id !== store.user!.id) : [])

  // Another date is only applied once the picker closes, as it can take a few steps.
  let picking = $state(false)
  let draft = $state.raw<{ id: string; value: Schedule }>()
  $effect(() => {
    if (picking) {
      untrack(() => { if (task) draft = { id: task.id, value: schedule(task) } })
      return
    }
    untrack(() => {
      if (!draft || !task || !current || draft.id !== task.id) return
      const { value } = draft
      const before = schedule(task)
      draft = undefined
      if ((Object.keys(value) as (keyof Schedule)[]).some((key) => value[key] !== before[key])) choose(task, current.reason, value)
    })
  })

  interface Choice { name: string; hint: string; icon: IconName; run: () => void }
  const choices = $derived.by<Record<'today' | 'tomorrow' | 'none', Choice> | undefined>(() => {
    if (!task || !current) return
    const { reason } = current
    return {
      today: { name: 'Today', hint: suggestion && reason !== 'good' ? 'Get ahead' : 'I’ll do it', icon: 'today', run: () => choose(task, reason, { due_date: today }) },
      tomorrow: { name: 'Tomorrow', hint: format(addDays(today, 1), { weekday: 'long' }), icon: 'tomorrow', run: () => choose(task, reason, { due_date: addDays(today, 1) }) },
      none: suggestion
        ? { name: 'Not now', hint: 'Leave it as it is', icon: 'right', run: () => choose(task, reason) }
        : skip
          ? { name: 'Skip it', hint: `Again ${formatDate(skip, today).replace('Tomorrow', 'tomorrow')}`, icon: 'repeat', run: () => letGo(task, reason) }
          : { name: 'Let it go', hint: 'Takes off the date', icon: 'close', run: () => letGo(task, reason) },
    }
  })

  let back = $state(false)
  /** Swiping to the right is for today, and to the left for tomorrow. */
  let swipe = $state.raw<Swipe | null>(null)
  /** How far the card was when it was let go. It goes on from there. */
  let thrown = 0
  let last = 0
  let knows = $state(!!localStorage.getItem('plan-swiped'))
  const act = (run: () => void, backwards = false, from = 0) => {
    back = backwards
    thrown = from
    run()
    void tick().then(() => {
      if (!task) announce('Your day')
      if (isLost()) toContent()
    })
  }

  /** Shown as done for a moment, before the next one comes. */
  let checking = $state('')
  function check() {
    const id = task?.id
    if (!id || checking) return
    checking = id
    setTimeout(() => {
      checking = ''
      if (task?.id === id) act(() => completeNow(task, current!.reason))
    }, still ? 0 : 260)
  }

  let later = $state<HTMLElement>()
  function onkeydown(event: KeyboardEvent) {
    if (isOff(event) || document.querySelector('dialog[open]') || event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || event.repeat) return
    if ((event.target as Element).closest('input, textarea, select, dialog, [popover], [data-task]')) return
    const { key } = event
    const actions: Record<string, (() => void) | undefined> = {
      1: choices && (() => act(choices.today.run)),
      2: choices && (() => act(choices.tomorrow.run)),
      3: choices && (() => later?.querySelector('button')?.click()),
      4: choices && (() => act(choices.none.run)),
      e: task && (() => act(() => completeNow(task, current!.reason))),
      o: task && (() => openTask(task.id)),
      Backspace: canGoBack ? () => act(goBack, true) : undefined,
    }
    const action = Object.hasOwn(actions, key) ? actions[key] : undefined
    if (!action) return
    event.preventDefault()
    action()
  }

  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  /** Cards leave to the left and come from the pile, or the other way around. */
  const leave = (element: Element) => {
    const from = thrown
    if (!from) return leaveByButton()
    const far = Math.sign(from) * (element.clientWidth * 1.2)
    return { duration: still ? 0 : 240, easing: cubicOut, css: (t: number, u: number) => `opacity: ${Math.min(1, t * 1.6)}; transform: ${tilted(from + (far - from) * u)}` }
  }
  const tilted = (x: number) => `translate(${x}px, ${Math.abs(x) * 0.05}px) rotate(${x * 0.035}deg)`
  const leaveByButton = () => ({ duration: still ? 0 : 240, easing: cubicOut, css: (t: number, u: number) => (back ? `opacity: ${t}; transform: translateY(${u * 14}px) scale(${1 - u * 0.04})` : `opacity: ${t}; transform: translateX(${u * -110}px) rotate(${u * -3}deg)`) })
  const arrive = (_: Element) => ({ duration: still ? 0 : 320, easing: cubicOut, css: (t: number, u: number) => (back ? `opacity: ${t}; transform: translateX(${u * -110}px) rotate(${u * -3}deg)` : `opacity: ${t}; transform: translateY(${u * 14}px) scale(${1 - u * 0.04})`) })

  // The day that came out of it.
  const day = $derived(myDay())
  /** Move a task with Alt and the arrow keys. */
  function onDayKey(event: KeyboardEvent) {
    const by = { ArrowUp: -1, ArrowDown: 1 }[event.key]
    const id = (event.target as Element).closest<HTMLElement>('[data-task]')?.dataset.task
    const index = day.findIndex((task) => task.id === id)
    if (!event.altKey || !by || index < 0) return
    event.preventDefault()
    const ids = day.map(({ id }) => id)
    if (index + by < 0 || index + by >= ids.length) return announce(by < 0 ? 'Already at the top' : 'Already at the bottom')
    ids.splice(index + by, 0, ...ids.splice(index, 1))
    saveOrder(ids)
    announce(`Moved to ${index + by + 1} of ${ids.length}`)
    const list = event.currentTarget as HTMLElement
    requestAnimationFrame(() => list.querySelector<HTMLElement>(`[data-task="${id}"] [data-open]`)?.focus())
  }
</script>

<svelte:window {onkeydown} />

<div class="plan">
  <div class="scene" style:color={inkOf(lightAt(hour))}>
    <Landscape {hour} high={110} {season} />
    <Weather {season} />
    <header>
      <h1>{current ? `${greeting}, ${store.user!.name.split(' ')[0]}` : 'Your day'}</h1>
      <p>{format(today, { weekday: 'long', day: 'numeric', month: 'long' })}</p>
    </header>
  </div>

  <div class="body">
    <p class="visually-hidden" aria-live="polite">{#if task && choices}{why}: {nameOf(task)}. {number} of {total}.{/if}</p>
    {#if task && choices}
      <div class={['pile', { more: next > 0, many: next > 1 }]}>
        {#key task.id}
          {const mine = untrack(() => task!.id)}
          {const held = $derived(swipe && mine === task?.id ? swipe : null)}
          <article aria-label="Task {number} of {total}" in:arrive|global out:leave class={{ held }} style:transform={held ? tilted(held.x) : undefined}
            {@attach swipes(() => mine === task?.id, (next) => { if (next) last = next.x; swipe = next }, (right) => { knows = true; act(right ? choices.today.run : choices.tomorrow.run, false, last) }, { mouse: true, about: 'plan-swiped' })}>
            <span class={['mark', 'today', { armed: held?.armed }]} style:opacity={held && held.x > 0 ? Math.min(1, held.x / 70) : 0} aria-hidden="true">Today</span>
            <span class={['mark', 'tomorrow', { armed: held?.armed }]} style:opacity={held && held.x < 0 ? Math.min(1, -held.x / 70) : 0} aria-hidden="true">Tomorrow</span>
            <p class="top"><span class={['why', current!.reason]}>{why}</span><span class="muted count">{number} of {total}</span></p>
            <div class={['name', { checking: checking === mine }]} style:--color={priorityColor(task.priority)}>
              <button type="button" class={['tick', { plain: task.priority === 4 }]} role="checkbox" aria-checked={checking === mine} aria-label="Complete {nameOf(task)}" title={shortcut('Complete it', 'e')} onclick={check}><Icon name="check" size={16} /></button>
              <h2><button type="button" title={shortcut('Open task', 'o')} onclick={() => openTask(task.id)}>{nameOf(task)}</button></h2>
            </div>
            {#if task.description}<p class="description muted"><Linkify text={task.description} /></p>{/if}
            <p class="details muted">
              <span><i class="dot" style:background={color(project(task.project_id)?.color ?? '')}></i>{project(task.project_id)?.name}</span>
              {#if task.parent_id && findTask(task.parent_id)}<span><Icon name="subtasks" size={15} />{nameOf(findTask(task.parent_id)!)}</span>{/if}
              {#if task.priority < 4}<span><i style:color={priorityColor(task.priority)}><Icon name="flag" size={15} /></i>{PRIORITY_NAMES[task.priority]}</span>{/if}
              {#if task.due_time}<span><Icon name="clock" size={15} />{formatTime(task.due_time)}</span>{/if}
              {#if task.recurrence}<span><Icon name="repeat" size={15} />{describeRule(task.recurrence)}</span>{/if}
              {#if subtasksOf(task.id).length}<span><Icon name="subtasks" size={15} />{subtasksOf(task.id).filter(({ completed_at }) => !completed_at).length} subtasks to do</span>{/if}
              {#each task.labels as label (label)}<span style:color={labelColor(label)}><Icon name="label" size={15} />{label}</span>{/each}
              {#if others.length}<span title="A new date is for everyone in this project"><Icon name="users" size={15} />Also for {others.length === 1 ? others[0].name : `${others.length} others`}</span>{/if}
            </p>
          </article>
        {/key}
      </div>

      {#snippet face(icon: IconName, name: string, hint: string, key: string)}
        <Icon name={icon} size={24} /><strong>{name}</strong><span class="hint truncate">{hint}</span>{#if lettersWork()}<kbd>{key}</kbd>{/if}
      {/snippet}
      {#snippet option({ icon, name, hint, run }: Choice, key: string, main = false)}
        <button type="button" class={{ main }} onclick={() => act(run)}>{@render face(icon, name, hint, key)}</button>
      {/snippet}
      <div class="choices" role="group" aria-label="When to do this">
        {@render option(choices.today, '1', true)}
        {@render option(choices.tomorrow, '2')}
        <div class="later" bind:this={later}>
          <Popover bind:open={picking} class="">
            {#snippet button()}{@render face('calendar', 'Later', 'Pick a day', '3')}{/snippet}
            {#snippet children(close)}
              {#if draft}<DatePicker value={draft.value} removable={false} {close} onchange={(change) => { back = false; draft = { id: draft!.id, value: change(draft!.value) } }} />{/if}
            {/snippet}
          </Popover>
        </div>
        {@render option(choices.none, '4')}
      </div>
      <div class="row small">
        <button type="button" class="quiet" disabled={!canGoBack} title="Take back the last choice (Backspace)" onclick={() => act(goBack, true)}><Icon name="left" size={16} />Back</button>
        <button type="button" class="quiet" title={shortcut('Complete it', 'e')} onclick={() => act(() => completeNow(task, current!.reason))}><Icon name="check" size={16} />Already done</button>
        <span class="grow"></span>
        <button type="button" class="quiet" title="Leave the rest as it is" onclick={() => act(finishPlan)}>That’s enough<Icon name="right" size={16} /></button>
      </div>
      {#if !knows}<p class="small muted tip touch">Or swipe the card: right for today, left for tomorrow</p>{/if}
    {:else}
      <section class="day" aria-label="Your day">
        {#if day.length}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div onkeydown={onDayKey}><TaskList tasks={day} showProject hideDate ondrop={saveOrder} /></div>
        {:else}
          <p class="nothing"><strong>Nothing planned</strong><span class="muted">A day off, or room for something new.</span></p>
        {/if}
        <AddTask defaults={{ due_date: today }} />
      </section>
      {#if day.length > 1}<p class="small muted tip">Drag tasks into the order you want to do them. Those with a time follow the clock.</p>{/if}
      <div class="row end">
        {#if canGoBack}<button type="button" class="quiet" onclick={() => act(goBack, true)}><Icon name="left" size={16} />Back</button>
        {:else if candidates().length}<button type="button" class="quiet" onclick={() => act(planAgain)}><Icon name="repeat" size={16} />Go through it again</button>{/if}
        <span class="grow"></span>
        <button type="button" class="btn primary" onclick={() => { finishPlan(); go('/today') }}>Start my day<Icon name="right" size={16} /></button>
      </div>
    {/if}

    {#if dots}
      <div class={['fullness', { over: fullness.over }]}>
        <div class="dots" aria-hidden="true">
          {#each { length: dots } as _, i}<i class={{ done: i < done, planned: i >= done && i < done + planned, extra: pace && i >= pace.count }}></i>{/each}
        </div>
        <p class="small muted" role="status">{fullness.text}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .plan { min-height: 100%; overflow-x: clip; }
  .plan { container-type: inline-size; }
  .scene { position: relative; max-width: 980px; height: clamp(250px, 39vh, 340px); margin: 0 auto; overflow: hidden; }
  @container (min-width: 981px) { .scene { border-radius: 0 0 28px 28px; } }
  /* Next to the house and the sun. */
  header { position: relative; padding: 38px 40px 0 54%; }
  h1 { font-size: 32px; overflow-wrap: anywhere; }
  header p { margin-top: 4px; font-size: 16px; opacity: 0.9; }
  /* A phone held sideways, where the card would cover the greeting. */
  @media (max-height: 480px) and (min-width: 761px) { header { padding: 26px 24px 0 34px; } h1 { font-size: 26px; } }
  .body { position: relative; max-width: 640px; margin: -92px auto 0; padding: 0 24px 60px; display: grid; gap: 16px; }

  /* The next cards show from under the current one. */
  .pile { position: relative; display: grid; margin-bottom: 14px; }
  .pile::before, .pile::after { content: ''; position: absolute; inset: 40% 14px -8px; border: 1px solid var(--line); border-radius: 18px; background: var(--bg-raised); opacity: 0; transition: opacity 0.2s; }
  .pile::before { inset: 40% 28px -15px; }
  .more::after, .many::before { opacity: 1; }
  article { grid-area: 1 / 1; z-index: 1; display: flex; flex-direction: column; min-height: 196px; padding: 20px 26px 22px; border: 1px solid var(--line); border-radius: 20px; background: var(--bg-raised); box-shadow: var(--shadow); position: relative; touch-action: pan-y; user-select: none; -webkit-user-select: none; transition: transform 0.2s ease-out; }
  article.held { transition: none; cursor: grabbing; }
  .mark { position: absolute; top: -14px; z-index: 1; padding: 4px 13px; border-radius: 99px; background: var(--bg-hover); color: var(--text); font-weight: 700; pointer-events: none; }
  .mark.today { left: 14px; }
  .mark.tomorrow { right: 14px; }
  .mark.armed { background: var(--accent); color: var(--on-accent); }
  .top { display: flex; justify-content: space-between; gap: 12px; font-size: 13.5px; }
  .why { font-weight: 650; color: var(--accent); }
  .overdue { color: var(--overdue); }
  .count { font-variant-numeric: tabular-nums; }
  .name { display: flex; align-items: flex-start; gap: 12px; margin: 16px 0 6px; }
  .tick {
    position: relative; flex: none; display: grid; place-items: center; width: 24px; height: 24px; margin-top: 4px; border: 2px solid var(--color); border-radius: 50%;
    background: color-mix(in srgb, var(--color) 12%, transparent); color: transparent; transition: background 0.15s, color 0.15s;
  }
  .tick.plain { border-width: 1.5px; background: none; }
  /* Easier to hit. */
  .tick::after { content: ''; position: absolute; inset: -10px; }
  @media (hover: hover) { .tick:hover { color: var(--color); } }
  .checking .tick { background: var(--color); color: var(--bg); }
  .checking h2 { color: var(--muted); text-decoration: line-through; }
  h2 { min-width: 0; font-size: 25px; line-height: 1.3; letter-spacing: -0.01em; overflow-wrap: anywhere; text-wrap: balance; }
  h2 button:hover { color: var(--accent); }
  .description { display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-line; }
  .details { display: flex; flex-wrap: wrap; gap: 6px 16px; margin-top: auto; padding-top: 16px; font-size: 13.5px; }
  .details span { display: inline-flex; align-items: center; gap: 6px; min-width: 0; overflow-wrap: anywhere; }

  .choices { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; }
  .choices > button, .later > :global(button) { position: relative; display: grid; justify-items: center; gap: 1px; width: 100%; min-width: 0; padding: 14px 8px 12px; border: 1px solid var(--line); border-radius: 14px; background: var(--bg-raised); text-align: center; transition: transform 0.12s, border-color 0.12s; }
  /* On a phone this would stay, as if it's the answer for the next task too. */
  @media (hover: hover) { .choices > button:hover, .later > :global(button:hover) { border-color: var(--accent); transform: translateY(-2px); } }
  .choices > button > :global(svg), .later > :global(button > svg) { margin-bottom: 5px; color: var(--accent); }
  .main { background: var(--accent) !important; border-color: var(--accent) !important; color: var(--on-accent); }
  .main :global(svg), .main .hint, .main kbd { color: inherit !important; }
  .hint { max-width: 100%; font-size: 12.5px; color: var(--muted); }
  kbd { position: absolute; top: 6px; right: 9px; color: var(--muted); font: 11.5px ui-monospace, monospace; }
  .quiet { display: inline-flex; align-items: center; gap: 5px; padding: 6px 8px; border-radius: 8px; color: var(--muted); }
  .quiet:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }

  .fullness { display: grid; justify-items: center; gap: 8px; padding-top: 8px; text-align: center; }
  .fullness p { max-width: 400px; text-wrap: balance; }
  .dots { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; }
  .dots i { width: 11px; height: 11px; border: 1.5px solid var(--line); border-radius: 50%; transition: background 0.25s, border-color 0.25s; }
  .dots .planned { background: var(--accent); border-color: var(--accent); }
  .dots .done { background: var(--accent-soft); border-color: var(--accent); }
  .dots .extra { background: var(--soon); border-color: var(--soon); }

  .day { padding: 12px 18px 8px; border: 1px solid var(--line); border-radius: 20px; background: var(--bg); box-shadow: var(--shadow); }
  .nothing { display: grid; justify-items: center; gap: 2px; padding: 34px 0 26px; }
  .tip { text-align: center; }
  @media (hover: hover) { .touch { display: none; } }
  @media (hover: none), (max-width: 760px) { kbd { display: none; } }
  @media (max-width: 760px) {
    .scene { height: 220px; }
    header { padding: 24px 20px 0; text-align: center; }
    h1 { font-size: 26px; }
    .body { padding: 0 14px 26px; gap: 12px; margin-top: -84px; }
    article { min-height: 172px; padding: 16px 18px 18px; }
    .name { margin-top: 12px; }
    h2 { font-size: 21px; }
    .tick { margin-top: 2px; }
    .choices { grid-template-columns: 1fr 1fr; gap: 8px; }
    .choices > button, .later > :global(button) { padding: 11px 8px 9px; }
    .day { padding: 8px 12px 6px; }
  }
  /* Between a phone and a tablet, the sun or moon is in the middle. */
  @media (min-width: 480px) and (max-width: 760px) { header { padding: 24px 20px 0 51%; text-align: left; } }
</style>
