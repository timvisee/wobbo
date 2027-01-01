<script lang="ts">
  // A column chart of a single series, with the values as a table too.
  interface Column {
    /** Unique, and in order. */
    key: string
    /** Below the column, where there is space. */
    label: string
    /** In the tooltip and table. */
    name: string
    value: number
  }
  let { columns, title, unit, target }: { columns: Column[]; title: string; unit: string; target?: { name: string; value: number } } = $props()

  const HEIGHT = 170
  const most = $derived(Math.max(...columns.map(({ value }) => value), target?.value ?? 0, 1))
  const step = $derived([1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000].find((step) => most / step <= 4) ?? Math.ceil(most / 4))
  const top = $derived(Math.ceil(most / step) * step)
  const ticks = $derived(Array.from({ length: top / step + 1 }, (_, i) => i * step))
  const y = (value: number) => (value / top) * HEIGHT

  let width = $state(600)
  /** Leave out labels that would run into each other, always keeping the last. */
  const every = $derived(Math.ceil(56 / (width / columns.length)))
  let active = $state<number>()
  const shown = $derived(active === undefined ? undefined : columns[active])

  function onkeydown(event: KeyboardEvent) {
    const to = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
    if (!to) return
    event.preventDefault()
    active = Math.min(Math.max((active ?? columns.length - 1) + to, 0), columns.length - 1)
  }
</script>

<figure>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="chart" role="img" aria-label="{title}. Use the arrow keys to read values, or open the table below." tabindex="0"
    {onkeydown} onfocus={() => (active ??= columns.length - 1)} onblur={() => (active = undefined)} onpointerleave={(event) => { if (event.pointerType !== 'touch') active = undefined }} onpointercancel={() => (active = undefined)}>
    <div class="ticks" style:height="{HEIGHT}px">
      {#each ticks as tick (tick)}<span style:bottom="{y(tick)}px">{tick}</span>{/each}
    </div>
    <div class="plot" style:height="{HEIGHT}px" bind:clientWidth={width}>
      {#each ticks as tick (tick)}<i class="line" style:bottom="{y(tick)}px"></i>{/each}
      <div class="columns">
        {#each columns as { key, value }, i (key)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class={['slot', { active: active === i }]} onpointerenter={() => (active = i)} onpointerdown={() => (active = i)}>
            <span class="column" style:height="{y(value)}px"></span>
          </div>
        {/each}
      </div>
      {#if target}
        <i class="target" style:bottom="{y(target.value)}px"></i>
        <span class="target-name" style:bottom="{y(target.value) + 2}px">{target.name} {target.value}</span>
      {/if}
      {#if shown && active !== undefined}
        <div class="tooltip" style:left="clamp(60px, {((active + 0.5) / columns.length) * 100}%, calc(100% - 60px))" style:bottom="{y(shown.value) + 8}px">
          <strong>{shown.value}</strong><span>{shown.name}</span>
        </div>
      {/if}
    </div>
    <div class="labels" style:grid-template-columns="repeat({columns.length}, minmax(0, 1fr))">
      {#each columns as { key, label }, i (key)}<span>{(columns.length - 1 - i) % every === 0 ? label : ''}</span>{/each}
    </div>
  </div>
  <div class="visually-hidden" aria-live="polite">{shown ? `${shown.name}: ${shown.value} ${unit}` : ''}</div>
  <details>
    <summary class="small muted">Show as table</summary>
    <table>
      <thead><tr><th>Period</th><th>{unit}</th></tr></thead>
      <tbody>{#each [...columns].reverse() as { key, name, value } (key)}<tr><td>{name}</td><td>{value}</td></tr>{/each}</tbody>
    </table>
    {#if target}<p class="small muted">{target.name}: {target.value}</p>{/if}
  </details>
</figure>

<style>
  figure { margin: 0; }
  .chart { display: grid; grid-template-columns: auto 1fr; column-gap: 8px; padding-top: 34px; border-radius: 6px; }
  .ticks { position: relative; min-width: 16px; }
  .ticks span { position: absolute; right: 0; transform: translateY(50%); }
  .ticks, .labels { color: var(--muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .plot { position: relative; }
  .line { position: absolute; inset-inline: 0; border-top: 1px solid var(--line-soft); }
  .line:first-child { border-color: var(--line); }
  .columns { position: absolute; inset: 0; display: flex; }
  .slot { flex: 1; min-width: 0; display: flex; align-items: flex-end; justify-content: center; padding: 0 1px; }
  .column { width: 100%; max-width: 24px; border-radius: 4px 4px 0 0; background: var(--accent); }
  .slot.active { background: var(--bg-hover); }
  .target { position: absolute; inset-inline: 0; height: 1.5px; pointer-events: none; background: repeating-linear-gradient(90deg, var(--muted) 0 6px, transparent 6px 10px); }
  .target-name { position: absolute; left: 0; padding: 0 5px 0 0; background: var(--bg); font-size: 12px; color: var(--muted); pointer-events: none; }
  .tooltip { position: absolute; z-index: 1; transform: translateX(-50%); display: grid; justify-items: center; padding: 5px 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg-raised); box-shadow: var(--shadow); font-size: 12.5px; line-height: 1.35; white-space: nowrap; pointer-events: none; }
  .tooltip strong { font-size: 15px; }
  .tooltip span { color: var(--muted); }
  .labels { grid-column: 2; display: grid; padding-top: 6px; text-align: center; white-space: nowrap; }
  .labels span { display: flex; justify-content: center; }
  .labels span:last-child { justify-content: flex-end; }
  details { margin-top: 10px; }
  summary { cursor: pointer; width: max-content; }
  table { margin-top: 8px; border-collapse: collapse; font-size: 14px; }
  th { text-align: left; font-size: 13px; color: var(--muted); text-transform: capitalize; }
  th, td { padding: 4px 28px 4px 0; border-bottom: 1px solid var(--line-soft); }
  td:last-child { font-variant-numeric: tabular-nums; }
</style>
