<script lang="ts">
  import {
    DAY_CODES, DAY_NAMES, describeRule, format, formatDate, formatTime, NTH_NAMES, daysInMonth, ordinal, weekday,
  } from '../lib/dates'
  import { uses } from '../lib/settings.svelte'
  import { flexibleRule, isFlexible, strictRule } from '../lib/chores'
  import { parseDate, reschedule } from '../lib/quickadd'
  import { endOf, withEnd } from '../lib/recurrence'
  import { store } from '../lib/store.svelte'
  import type { Schedule } from '../lib/types'
  import Days from './Days.svelte'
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
  const rule = $derived(value.recurrence && withEnd(value.recurrence, null))
  const end = $derived(value.recurrence && endOf(value.recurrence))
  const setEnd = (date: string | null) => onchange((current) => ({ ...current, recurrence: current.recurrence && withEnd(current.recurrence, date) }))
  let text = $state('')
  const typed = $derived(parseDate(text, { today, now: new Date().toTimeString().slice(0, 5), flexible: isFlexible(value) || uses('chores') }))

  const repeats = $derived.by(() => {
    const date = value.due_date ?? today
    const day = Number(date.slice(8))
    const nth = day + 7 > daysInMonth(date) ? -1 : Math.ceil(day / 7)
    const options = [
      ['FREQ=DAILY', 'Every day'],
      ['FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR', 'Every weekday'],
      [`FREQ=WEEKLY;BYDAY=${DAY_CODES[weekday(date)]}`, `Every ${DAY_NAMES[weekday(date)]}`],
      [`FREQ=MONTHLY;BYMONTHDAY=${day}`, `Every month on the ${ordinal(day)}`],
      [`FREQ=MONTHLY;BYDAY=${nth}${DAY_CODES[weekday(date)]}`, `Every ${NTH_NAMES[nth]} ${DAY_NAMES[weekday(date)]} of the month`],
      ['FREQ=YEARLY', `Every year on ${format(date, { day: 'numeric', month: 'long' })}`],
    ]
    if (rule && !options.some(([other]) => other === rule)) {
      const words = describeRule(rule)
      options.unshift([rule, words[0].toUpperCase() + words.slice(1)])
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
    onchange((current) => (date ? { ...current, due_date: date, recurrence: current.recurrence && ((endOf(current.recurrence) ?? date) < date ? withEnd(current.recurrence, null) : current.recurrence) } : { due_date: null, due_time: null, recurrence: null }))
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
    <input class="field" data-autofocus bind:value={text} placeholder="Like “every Friday 9:00”" aria-label="Type a date" />
    <!-- Always there, or screen readers don't say what changes in it. -->
    <p class="small muted" role="status">
      {#if text}
        {#if typed.due_date}
          ↵ {formatDate(preview.due_date ?? typed.due_date, today)} {preview.due_time ? formatTime(preview.due_time) : ''} {preview.recurrence ? `· ${describeRule(preview.recurrence)}` : ''}
        {:else}
          Try “tomorrow 17:00” or “every 2 weeks”
        {/if}
      {/if}
    </p>
  </form>
  <Days value={value.due_date} onpick={pick} />

  <div class="options">
    <div class="time">
    <label>
      <span>Time</span>
      <input class="field" type="time" value={value.due_time ?? ''}
        onchange={(event) => { const due_time = event.currentTarget.value || null; onchange((current) => ({ ...current, due_date: current.due_date ?? today, due_time })) }} />
    </label>
    {#if value.due_time}<button type="button" class="icon-btn" aria-label="Clear" title="Without a time" onclick={() => onchange((current) => ({ ...current, due_time: null }))}><Icon name="close" size={15} /></button>{/if}
    </div>
    <label>
      <span>Repeat</span>
      <select class="field" value={rule ?? ''}
        onchange={(event) => { const recurrence = event.currentTarget.value || null; onchange((current) => ({ ...current, due_date: current.due_date ?? today, recurrence: recurrence && withEnd(recurrence, current.recurrence && endOf(current.recurrence)) })) }}>
        <option value="">Never</option>
        {#each repeats as [rule, name] (rule)}<option value={rule}>{name}</option>{/each}
      </select>
    </label>
    <!-- Longer than the field. -->
    {#if rule && describeRule(rule).length > 24}<p class="small muted whole">{describeRule(rule)}</p>{/if}
    {#if rule}
      <div class="time">
        <label>
          <span>Until</span>
          <input class="field" type="date" min={value.due_date} title="The last day that it can be due" value={end ?? ''} onchange={(event) => {
            const date = event.currentTarget.value || null
            // Halfway typing a year, it's the year 2 or 20.
            if (!date || date >= (value.due_date ?? today)) setEnd(date)
          }} />
        </label>
        {#if end}<button type="button" class="icon-btn" aria-label="Repeat without an end" title="Without an end" onclick={() => setEnd(null)}><Icon name="close" size={15} /></button>{/if}
      </div>
    {/if}
    {#if canFlex && (flex || uses('chores'))}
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
  .picker { width: min(calc(272px * var(--text-size, 1)), 100vw - 18px); padding: 12px; display: grid; gap: 10px; }
  form p { margin-top: 5px; }
  .options { display: grid; gap: 6px; }
  .options label { display: grid; grid-template-columns: calc(56px * var(--text-size, 1)) 1fr; align-items: center; }
  .time { display: flex; align-items: center; gap: 4px; }
  .time label { flex: 1; min-width: 0; }
  .options .flex { grid-template-columns: 16px 1fr; align-items: start; gap: 8px; margin-left: calc(56px * var(--text-size, 1)); font-size: 14px; }
  .flex input { margin: 3px 0 0; }
  .flex .small { display: block; line-height: 1.35; }
  .options .field { padding: 5px 8px; min-width: 0; }
  .whole { margin: -2px 0 0 calc(56px * var(--text-size, 1)); line-height: 1.35; }
  .clear { padding: 5px; }
</style>
