<script lang="ts">
  import {
    DAY_CODES, DAY_NAMES, addDays, addMonths, daysInMonth, describeRule, format, formatDate, formatTime, ordinal, weekday,
  } from '../lib/dates'
  import { parse } from '../lib/quickadd'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import type { Schedule } from '../lib/types'
  import Icon from './Icon.svelte'

  let { value, onchange, close }: { value: Schedule; onchange: (value: Schedule) => void; close: () => void } = $props()

  const today = $derived(store.today)
  // svelte-ignore state_referenced_locally
  let month = $state(`${(value.due_date ?? store.today).slice(0, 8)}01`)
  let text = $state('')
  const weekStart = $derived(settings().week_start)
  const names = $derived(DAY_NAMES.map((_, i) => DAY_NAMES[(i + weekStart) % 7]))
  const typed = $derived(parse(text, { today }))

  const shortcuts = $derived([
    ['Today', today, 'today'],
    ['Tomorrow', addDays(today, 1), 'tomorrow'],
    ['Weekend', addDays(today, (5 - weekday(today) + 7) % 7), 'weekend'],
    ['Next week', addDays(today, 7 - weekday(today)), 'week'],
  ] as const)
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

  function pick(date: string | null) {
    onchange(date ? { ...value, due_date: date } : { due_date: null, due_time: null, recurrence: null })
    close()
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (typed.due_date) {
      onchange({
        due_date: typed.due_date,
        due_time: typed.due_time ?? null,
        recurrence: typed.recurrence ?? null,
      })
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
          ↵ {formatDate(typed.due_date, today)} {typed.due_time ? formatTime(typed.due_time) : ''} {typed.recurrence ? `· ${describeRule(typed.recurrence)}` : ''}
        {:else}
          Try “tomorrow 17:00” or “every 2 weeks”
        {/if}
      </p>
    {/if}
  </form>
  <div class="shortcuts">
    {#each shortcuts as [name, date, icon]}
      <button type="button" class={{ current: value.due_date === date }} onclick={() => pick(date)}>
        <Icon name={icon} size={16} /><span class="grow">{name}</span><span class="muted">{format(date, { weekday: 'short', day: 'numeric' })}</span>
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
        onchange={(event) => onchange({ ...value, due_date: value.due_date ?? today, due_time: event.currentTarget.value || null })} />
    </label>
    <label>
      <span>Repeat</span>
      <select class="field" value={value.recurrence ?? ''}
        onchange={(event) => onchange({ ...value, due_date: value.due_date ?? today, recurrence: event.currentTarget.value || null })}>
        <option value="">Never</option>
        {#each repeats as [rule, name] (rule)}<option value={rule}>{name}</option>{/each}
      </select>
    </label>
  </div>
  {#if value.due_date}
    <button type="button" class="btn danger clear" onclick={() => pick(null)}>Remove date</button>
  {/if}
</div>

<style>
  .picker { width: 272px; padding: 12px; display: grid; gap: 10px; }
  form p { margin-top: 5px; }
  .shortcuts { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; }
  .shortcuts button { display: flex; align-items: center; gap: 6px; padding: 5px 7px; border-radius: 6px; font-size: 13px; }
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
  .options .field { padding: 5px 8px; min-width: 0; }
  .clear { padding: 5px; }
</style>
