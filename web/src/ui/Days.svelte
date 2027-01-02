<script lang="ts">
  // The usual days as boxes, and a calendar for the others.
  import { DAY_NAMES, addDays, addMonths, daysInMonth, format, weekday } from '../lib/dates'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    value: string | null
    onpick: (date: string) => void
    /** Only show the calendar when asked for. */
    compact?: boolean
  }
  let { value, onpick, compact = false }: Props = $props()

  const today = $derived(store.today)
  // svelte-ignore state_referenced_locally
  let month = $state(`${(value ?? store.today).slice(0, 8)}01`)
  let open = $state(false)
  let toggle = $state<HTMLButtonElement>()
  const weekStart = $derived(settings().week_start)
  const names = $derived(DAY_NAMES.map((_, i) => DAY_NAMES[(i + weekStart) % 7]))
  const shortcuts = $derived(([
    ['Today', today, 'today'],
    ['Tomorrow', addDays(today, 1), 'tomorrow'],
    ['Weekend', addDays(today, (5 - weekday(today) + 7) % 7), 'weekend'],
    ['Next week', addDays(today, 7 - weekday(today)), 'week'],
  ] as const).filter(([, date], i, all) => all.findIndex((other) => other[1] === date) === i)) // Such as tomorrow being the weekend.
  const days = $derived(Array.from({ length: daysInMonth(month) }, (_, i) => addDays(month, i)))
  const isOther = $derived(!!value && !shortcuts.some(([, date]) => date === value))
  const short = (date: string) =>
    format(date, { weekday: 'short', day: 'numeric', month: 'short', year: date.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric' })

  function pick(date: string) {
    onpick(date)
    if (open) toggle?.focus()
    open = false
  }
  function onToggle() {
    open = !open
    month = `${(value ?? today).slice(0, 8)}01`
  }
</script>

<div class="shortcuts">
  {#each shortcuts as [name, date, icon] (name)}
    <button type="button" class={{ current: value === date }} aria-pressed={value === date} onclick={() => pick(date)}>
      <Icon name={icon} size={18} />
      <span class="text"><span class="truncate">{name}</span><span class="when muted truncate">{format(date, { weekday: 'short', day: 'numeric', month: 'short' })}</span></span>
    </button>
  {/each}
  {#if compact}
    <button type="button" class={['other', { current: isOther }]} aria-expanded={open} bind:this={toggle} onclick={onToggle}>
      <Icon name="calendar" size={18} />
      <span class="text grow"><span class="truncate">Another day</span>{#if isOther}<span class="when muted truncate">{short(value!)}</span>{/if}</span>
      <span class={['chevron', { open }]}><Icon name="down" size={16} /></span>
    </button>
  {/if}
</div>

{#if !compact || open}
  <div class="row month">
    <strong class="grow" aria-live="polite">{format(month, { month: 'long', year: 'numeric' })}</strong>
    <button type="button" class="icon-btn" aria-label="Previous month" onclick={() => (month = addMonths(month, -1))}>‹</button>
    <button type="button" class="icon-btn" aria-label="Next month" onclick={() => (month = addMonths(month, 1))}>›</button>
  </div>
  <div class="grid">
    {#each names as name (name)}<span class="muted" title={name}>{name[0]}</span>{/each}
    {#each days as date, i (date)}
      <button
        type="button"
        style:grid-column-start={i === 0 ? ((weekday(date) - weekStart + 7) % 7) + 1 : undefined}
        class={{ past: date < today, today: date === today, current: date === value }}
        aria-label={format(date, { dateStyle: 'full' })}
        aria-pressed={date === value}
        onclick={() => pick(date)}>{i + 1}</button>
    {/each}
  </div>
{/if}

<style>
  .shortcuts { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .shortcuts button { display: flex; align-items: center; gap: 9px; min-width: 0; padding: 6px 9px; border: 1px solid var(--line); border-radius: 8px; font-size: 13.5px; font-weight: 600; text-align: left; }
  .shortcuts button:not(.other):last-child:nth-child(odd), .shortcuts .other:nth-child(odd) { grid-column: 1 / -1; }
  .shortcuts button :global(svg) { flex: none; }
  .text { display: grid; min-width: 0; line-height: 1.3; }
  .when { font-size: 12px; font-weight: 400; }
  .chevron { display: flex; transition: transform 0.15s; }
  .chevron.open { transform: rotate(180deg); }
  .shortcuts button:hover, .grid button:hover { background: var(--bg-hover); }
  .month { gap: 0; padding-left: 6px; }
  .month .icon-btn { font-size: 20px; }
  .grid { display: grid; grid-template-columns: repeat(7, 1fr); text-align: center; font-size: 13px; gap: 1px; }
  .grid button { height: 30px; border-radius: 6px; text-align: center; font-variant-numeric: tabular-nums; }
  .grid .past { color: var(--muted); }
  .grid .today { color: var(--today); font-weight: 700; }
  .shortcuts .current, .grid .current { background: var(--accent) !important; color: var(--on-accent); }
  .current .muted { color: inherit; }
  @media (hover: none) { .grid button { height: 37px; } }
</style>
