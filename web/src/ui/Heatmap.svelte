<script lang="ts">
  // A year of days, darker when more happened. Also as a table, per month.
  import { DAY_NAMES, format } from '../lib/dates'
  import { LEVELS, levelOf, thresholds, weeksUntil } from '../lib/heatmap'
  import { settings } from '../lib/settings.svelte'
  import { store } from '../lib/store.svelte'

  let { counts, title, unit }: { counts: Map<string, number>; title: string; unit: string } = $props()

  const weeks = $derived(weeksUntil(store.today, settings().week_start))
  const days = $derived(weeks.flatMap(({ days }) => days).filter((day) => day !== null))
  const steps = $derived(thresholds(days.map((day) => counts.get(day) ?? 0)))
  const total = $derived(days.reduce((sum, day) => sum + (counts.get(day) ?? 0), 0))
  const months = $derived.by(() => {
    const sums = new Map<string, number>()
    for (const day of days) sums.set(day.slice(0, 7), (sums.get(day.slice(0, 7)) ?? 0) + (counts.get(day) ?? 0))
    return [...sums].reverse()
  })

  let active = $state<string>()
  const place = $derived.by(() => {
    const index = active ? days.indexOf(active) : -1
    return index < 0 ? undefined : { week: Math.floor(index / 7), row: index % 7 }
  })
  const describe = (day: string) => `${(counts.get(day) ?? 0).toLocaleString()} ${counts.get(day) === 1 ? unit.replace(/s$/, '') : unit}`
  const nameOf = (day: string) => format(day, { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })

  function onkeydown(event: KeyboardEvent) {
    const by = { ArrowLeft: -7, ArrowRight: 7, ArrowUp: -1, ArrowDown: 1 }[event.key]
    if (!by) return
    event.preventDefault()
    const index = active ? days.indexOf(active) : days.length - 1
    active = days[Math.min(Math.max(index + by, 0), days.length - 1)]
  }
  const onpointer = (event: PointerEvent) => (active = (event.target as HTMLElement).dataset.day)
  /** What happened lately matters most. */
  const toEnd = (element: HTMLElement) => void (element.scrollLeft = element.scrollWidth)
</script>

<figure>
  <div class="scroll" {@attach toEnd}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="chart" role="img" aria-label="{title}. {total.toLocaleString()} in the past year. Use the arrow keys to read days, or open the table below." tabindex="0"
      {onkeydown} onfocus={() => (active ??= days.at(-1))} onblur={() => (active = undefined)} onpointerover={onpointer} onpointerdown={onpointer} onpointerleave={(event) => { if (event.pointerType !== 'touch') active = undefined }} onpointercancel={() => (active = undefined)}>
      <div class="names">
        {#each { length: 7 }, row (row)}<span>{row % 2 === 0 ? DAY_NAMES[(row + settings().week_start) % 7].slice(0, 3) : ''}</span>{/each}
      </div>
      <div class="weeks">
        {#each weeks as { days, month }, i (i)}
          <div class="week">
            <span class="month">{month}</span>
            {#each days as day, row (row)}
              {#if day}<i data-day={day} data-level={levelOf(counts.get(day) ?? 0, steps)} class={{ active: day === active }}></i>{/if}
            {/each}
          </div>
        {/each}
        {#if active && place}
          <div class="tooltip" style:left="clamp(80px, {((place.week + 0.5) / weeks.length) * 100}%, calc(100% - 80px))" style:top="calc(20px + (100% - 20px) * {place.row / 7})">
            <strong>{describe(active)}</strong><span>{nameOf(active)}</span>
          </div>
        {/if}
      </div>
    </div>
  </div>
  <div class="visually-hidden" aria-live="polite">{active ? `${nameOf(active)}: ${describe(active)}` : ''}</div>
  <div class="below">
    <details>
      <summary class="small muted">Show as table</summary>
      <table>
        <thead><tr><th>Month</th><th>{unit}</th></tr></thead>
        <tbody>{#each months as [month, count] (month)}<tr><td>{format(`${month}-01`, { month: 'long', year: 'numeric' })}</td><td>{count.toLocaleString()}</td></tr>{/each}</tbody>
      </table>
    </details>
    <p class="legend small muted" aria-hidden="true">Less {#each { length: LEVELS + 1 }, level (level)}<i data-level={level} title={level ? `From ${steps[level - 1]}` : 'None'}></i>{/each} More</p>
  </div>
</figure>

<style>
  figure { margin: 0; }
  /* With room for the tooltip, and the outline of the last row. */
  .scroll { overflow: auto hidden; padding: 46px 0 4px; margin: -40px 0 -4px; }
  .chart { display: flex; gap: 8px; min-width: 700px; border-radius: 6px; }
  .names { display: grid; grid-template-rows: repeat(7, 1fr); gap: 3px; padding-top: 20px; font-size: 11.5px; line-height: 1; color: var(--muted); }
  /* Without a height, as the squares decide how high a row is. */
  .names span { display: flex; align-items: center; align-self: center; height: 0; }
  .weeks { position: relative; flex: 1; display: grid; grid-template-columns: repeat(53, 1fr); gap: 3px; }
  .week { display: grid; grid-template: 17px / minmax(0, 1fr); align-content: start; gap: 3px; min-width: 0; }
  .month { height: 17px; font-size: 11.5px; color: var(--muted); white-space: nowrap; }
  i { display: block; aspect-ratio: 1; border-radius: 3px; background: var(--bg-hover); box-shadow: inset 0 0 0 1px var(--line-soft); }
  [data-level='1'] { background: color-mix(in oklab, var(--accent) 30%, var(--bg)); }
  [data-level='2'] { background: color-mix(in oklab, var(--accent) 52%, var(--bg)); }
  [data-level='3'] { background: color-mix(in oklab, var(--accent) 76%, var(--bg)); }
  [data-level='4'] { background: var(--accent); }
  i.active { outline: 2px solid var(--text); outline-offset: 1px; }
  .tooltip { position: absolute; z-index: 1; transform: translate(-50%, calc(-100% - 6px)); display: grid; justify-items: center; padding: 5px 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg-raised); box-shadow: var(--shadow); font-size: 12.5px; line-height: 1.35; white-space: nowrap; pointer-events: none; }
  .tooltip span { color: var(--muted); }
  .below { display: flex; justify-content: space-between; align-items: flex-start; gap: 20px; margin-top: 10px; }
  .legend { display: flex; align-items: center; gap: 3px; flex: none; }
  .legend i { width: 12px; }
  .legend i:first-of-type { margin-left: 5px; }
  .legend i:last-of-type { margin-right: 5px; }
  summary { cursor: pointer; width: max-content; }
  table { margin-top: 8px; border-collapse: collapse; font-size: 14px; }
  th { text-align: left; font-size: 13px; color: var(--muted); text-transform: capitalize; }
  th, td { padding: 4px 28px 4px 0; border-bottom: 1px solid var(--line-soft); }
  td:last-child { font-variant-numeric: tabular-nums; }
</style>
