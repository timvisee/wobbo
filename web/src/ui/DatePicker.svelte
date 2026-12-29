<script lang="ts">
  import {
    DAY_CODES, DAY_NAMES, addDays, addMonths, daysInMonth, describeRule, format, formatDate, formatTime, ordinal, weekday,
  } from '../lib/dates'
  import { flexibleRule, isFlexible, strictRule } from '../lib/chores'
  import { parse, reschedule } from '../lib/quickadd'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import type { Schedule } from '../lib/types'
  import Icon from './Icon.svelte'

  interface Props {
    value: Schedule
    /** Called with what to do to a schedule. This may be used for several tasks, which keep what isn't picked. */
    onchange: (change: (current: Schedule) => Schedule) => void
    close: () => void
    /** Offer to remove the date, by default when there is one. */
    removable?: boolean
  }
  let { value, onchange, close, removable = !!value.due_date }: Props = $props()

  const today = $derived(store.today)
  // svelte-ignore state_referenced_locally
  let month = $state(`${(value.due_date ?? store.today).slice(0, 8)}01`)
  let text = $state('')
  const weekStart = $derived(settings().week_start)
  const names = $derived(DAY_NAMES.map((_, i) => DAY_NAMES[(i + weekStart) % 7]))
  const typed = $derived(parse(text, { today, now: new Date().toTimeString().slice(0, 5) }))

  const shortcuts = $derived(([
    ['Today', today, 'today'],
    ['Tomorrow', addDays(today, 1), 'tomorrow'],
    ['Weekend', addDays(today, (5 - weekday(today) + 7) % 7), 'weekend'],
    ['Next week', addDays(today, 7 - weekday(today)), 'week'],
  ] as const).filter(([, date], i, all) => all.findIndex((other) => other[1] === date) === i)) // Such as tomorrow being the weekend.
  const days = $derived(Array.from({ length: daysInMonth(month) }, (_, i) => addDays(month, i)))

  const repeats = $derived.by(() => {
    const date = value.due_date ?? today
    const day = Number(date.slice(8))
    const options = [
      ['FREQ=DAILY', 'Every day'],
      ['FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR', 'Every weekday'],
      [`FREQ=WEEKLY;BYDAY=${DAY_CODES[weekday(date)]}`, `Every ${DAY_NAMES[weekday(date)]}`],
      [`FREQ=MONTHLY;BYMONTHDAY=${day}`, `Every month on the ${ordinal(day)}`],
      ['FREQ=YEARLY', `Every year on ${format(date, { day: 'numeric', month: 'long' })}`],
    ]
    if (value.recurrence && !options.some(([rule]) => rule === value.recurrence)) {
      const words = describeRule(value.recurrence)
      options.unshift([value.recurrence, words[0].toUpperCase() + words.slice(1)])
    }
    return options
  })

  /** Offered when that means something for this schedule. */
  const canFlex = $derived(!!value.recurrence && !!flexibleRule(value.recurrence))
  const flex = $derived(isFlexible(value))
  const setFlex = (on: boolean) =>
    onchange((current) => ({ ...current, recurrence: current.recurrence && ((on ? flexibleRule(current.recurrence) : strictRule(current.recurrence)) ?? current.recurrence) }))

  const preview = $derived(reschedule(value, typed, today))

  function pick(date: string | null) {
    onchange((current) => (date ? { ...current, due_date: date } : { due_date: null, due_time: null, recurrence: null }))
    close()
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (typed.due_date) {
      const parsed = typed
      onchange((current) => reschedule(current, parsed, today))
    }
    if (typed.due_date || !text) close()
  }
</script>

<div class="picker">
  <form onsubmit={submit}>
    <input class="field" data-autofocus bind:value={text} placeholder="Type a date, “every Friday 9:00”" aria-label="Type a date" />
    {#if text}
      <p class="small muted">
        {#if typed.due_date}
          ↵ {formatDate(preview.due_date ?? typed.due_date, today)} {preview.due_time ? formatTime(preview.due_time) : ''} {preview.recurrence ? `· ${describeRule(preview.recurrence)}` : ''}
        {:else}
          Try “tomorrow 17:00” or “every 2 weeks”
        {/if}
      </p>
    {/if}
  </form>
  <div class="shortcuts">
    {#each shortcuts as [name, date, icon]}
      <button type="button" class={{ current: value.due_date === date }} onclick={() => pick(date)}>
        <Icon name={icon} size={18} />
        <span class="text"><span class="truncate">{name}</span><span class="when muted truncate">{format(date, { weekday: 'short', day: 'numeric', month: 'short' })}</span></span>
      </button>
    {/each}
  </div>

  <div class="row month">
    <strong class="grow">{format(month, { month: 'long', year: 'numeric' })}</strong>
    <button type="button" class="icon-btn" aria-label="Previous month" onclick={() => (month = addMonths(month, -1))}>‹</button>
    <button type="button" class="icon-btn" aria-label="Next month" onclick={() => (month = addMonths(month, 1))}>›</button>
  </div>
  <div class="grid">
    {#each names as name (name)}<span class="muted" title={name}>{name[0]}</span>{/each}
    {#each days as date, i (date)}
      <button
        type="button"
        style:grid-column-start={i === 0 ? ((weekday(date) - weekStart + 7) % 7) + 1 : undefined}
        class={{ past: date < today, today: date === today, current: date === value.due_date }}
        aria-label={format(date, { dateStyle: 'full' })}
        aria-pressed={date === value.due_date}
        onclick={() => pick(date)}>{i + 1}</button>
    {/each}
  </div>

  <div class="options">
    <label>
      <span>Time</span>
      <input class="field" type="time" value={value.due_time ?? ''}
        onchange={(event) => { const due_time = event.currentTarget.value || null; onchange((current) => ({ ...current, due_date: current.due_date ?? today, due_time })) }} />
    </label>
    <label>
      <span>Repeat</span>
      <select class="field" value={value.recurrence ?? ''}
        onchange={(event) => { const recurrence = event.currentTarget.value || null; onchange((current) => ({ ...current, due_date: current.due_date ?? today, recurrence })) }}>
        <option value="">Never</option>
        {#each repeats as [rule, name] (rule)}<option value={rule}>{name}</option>{/each}
      </select>
    </label>
    {#if canFlex}
      <label class="flex">
        <input type="checkbox" checked={flex} onchange={(event) => setFlex(event.currentTarget.checked)} />
        <span>Roughly{#if flex}<span class="small muted">Shows up in Today when it’s about time, and is never overdue. Doing it starts over from that day.</span>{/if}</span>
      </label>
    {/if}
  </div>
  {#if removable}
    <button type="button" class="btn danger clear" onclick={() => pick(null)}>Remove date</button>
  {/if}
</div>

<style>
  .picker { width: 272px; padding: 12px; display: grid; gap: 10px; }
  form p { margin-top: 5px; }
  .shortcuts { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .shortcuts button { display: flex; align-items: center; gap: 9px; min-width: 0; padding: 6px 9px; border: 1px solid var(--line); border-radius: 8px; font-size: 13.5px; font-weight: 600; text-align: left; }
  .shortcuts button:last-child:nth-child(odd) { grid-column: 1 / -1; }
  .shortcuts button :global(svg) { flex: none; }
  .text { display: grid; min-width: 0; line-height: 1.3; }
  .when { font-size: 12px; font-weight: 400; }
  .shortcuts button:hover, .grid button:hover { background: var(--bg-hover); }
  .month { gap: 0; padding-left: 6px; }
  .month .icon-btn { font-size: 20px; }
  .grid { display: grid; grid-template-columns: repeat(7, 1fr); text-align: center; font-size: 13px; gap: 1px; }
  .grid button { height: 30px; border-radius: 6px; text-align: center; font-variant-numeric: tabular-nums; }
  .grid .past { color: var(--muted); }
  .grid .today { color: var(--today); font-weight: 700; }
  .picker .current { background: var(--accent) !important; color: var(--on-accent); }
  .picker .current .muted { color: inherit; }
  .options { display: grid; gap: 6px; }
  .options label { display: grid; grid-template-columns: 56px 1fr; align-items: center; }
  .options .flex { grid-template-columns: 16px 1fr; align-items: start; gap: 8px; margin-left: 56px; font-size: 14px; }
  .flex input { margin: 3px 0 0; }
  .flex .small { display: block; line-height: 1.35; }
  .options .field { padding: 5px 8px; min-width: 0; }
  .clear { padding: 5px; }
</style>
