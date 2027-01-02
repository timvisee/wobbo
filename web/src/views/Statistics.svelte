<script lang="ts">
  import { isOverdue } from '../lib/chores'
  import { addDays, DAY_NAMES, daysBetween, format, localDate } from '../lib/dates'
  import { settings } from '../lib/settings.svelte'
  import { countsWaiting } from '../lib/completed.svelte'
  import { busiestWeekday, countBy, longestStreak, periods, startOf, startOfWeek, streak, type Unit } from '../lib/stats'
  import { openTasks, project, remembered, store } from '../lib/store.svelte'
  import { connection, load } from '../lib/sync.svelte'
  import { color } from '../lib/theme.svelte'
  import { showError } from '../lib/toasts.svelte'
  import Heatmap from '../ui/Heatmap.svelte'
  import Columns from '../ui/Columns.svelte'
  import Empty from '../ui/Empty.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  interface Stats {
    total: number
    recent: { at: number; project_id: string | null }[]
  }
  const RANGES = {
    days: { name: '30 days', unit: 'day', count: 30 },
    weeks: { name: '12 weeks', unit: 'week', count: 12 },
    months: { name: '12 months', unit: 'month', count: 12 },
  } satisfies Record<string, { name: string; unit: Unit; count: number }>

  let stats = $state.raw<Stats>()
  let failed = $state(false)
  $effect(() => {
    // Load again whenever anything changes.
    void store.tasks
    void connection.loads
    load<Stats>('/stats').then((result) => { stats = result; failed = !result }).catch((error) => { failed = !stats; showError(error) })
  })

  const range = remembered<keyof typeof RANGES>('statistics', 'days')
  const { unit, count } = $derived(RANGES[range.value] ?? RANGES.days)
  const { goal, week_start } = $derived(settings())
  const { today } = $derived(store)

  const counted = countsWaiting(() => stats?.recent ?? [])
  const completed = $derived(counted.all.map(({ at, project_id }) => ({ day: localDate(at), project_id })))
  const byDay = $derived(countBy(completed, ({ day }) => day))
  const days = $derived(new Set(byDay.keys()))
  const between = (from: string, to: string) => completed.filter(({ day }) => day >= from && day <= to).length

  const done = $derived(byDay.get(today) ?? 0)
  const week = $derived(startOfWeek(today, week_start))
  const thisWeek = $derived(between(week, today))
  // Up to the same day, so that the comparison is fair.
  const lastWeek = $derived(between(addDays(week, -7), addDays(today, -7)))
  const inARow = $derived(streak(days, today))
  const longest = $derived(longestStreak(days))
  const busiest = $derived(busiestWeekday(byDay))
  const streakText = $derived.by(() => {
    if (inARow && !done) return 'Complete a task to keep it going'
    if (longest > inARow) return `Longest was ${longest} ${longest === 1 ? 'day' : 'days'}`
    return inARow > 1 ? 'Your longest so far' : 'Days in a row with a completed task'
  })
  const open = $derived(openTasks())
  const overdue = $derived(open.filter((task) => isOverdue(task, today)).length)

  const starts = $derived(periods(today, unit, count, week_start))
  const perPeriod = $derived(countBy(completed, ({ day }) => startOf(day, unit, week_start)))
  const columns = $derived(starts.map((key) => ({
    key,
    label: format(key, unit === 'month' ? { month: 'short' } : { day: 'numeric', month: 'short' }),
    name: unit === 'day' ? format(key, { weekday: 'short', day: 'numeric', month: 'short' })
      : unit === 'week' ? `Week of ${format(key, { day: 'numeric', month: 'short' })}`
      : format(key, { month: 'long', year: 'numeric' }),
    value: perPeriod.get(key) ?? 0,
  })))
  const inRange = $derived(completed.filter(({ day }) => day >= starts[0]))
  /** Days in range, not counting those before the first completed task. */
  const active = $derived(inRange.length ? daysBetween([starts[0], ...days].filter((day) => day >= starts[0] && days.has(day)).sort()[0], today) + 1 : 0)

  const projects = $derived.by(() => {
    const rows = [...countBy(inRange, ({ project_id }) => (project_id && project(project_id) ? project_id : ''))]
      .map(([id, value]) => ({ id, value, name: project(id)?.name ?? 'Deleted or left', color: project(id)?.color ?? 'gray' }))
      .sort((a, b) => b.value - a.value)
    const rest = rows.slice(8)
    if (rest.length < 2) return rows
    return [...rows.slice(0, 8), { id: 'rest', value: rest.reduce((sum, { value }) => sum + value, 0), name: `${rest.length} other projects`, color: 'gray' }]
  })
  const comparison = $derived.by(() => {
    const more = thisWeek - lastWeek
    if (!more) return 'Same as last week by now'
    return `${Math.abs(more)} ${more > 0 ? 'more' : 'fewer'} than last week by now`
  })
</script>

<div class="page">
  <header><h1>Statistics</h1></header>
  {#if stats}
    <dl class="tiles">
      <div>
        <dt><Icon name="goal" size={16} />Completed today</dt><dd>{done}{#if goal}<small>of {goal}</small>{/if}</dd>
        {#if goal}
          <dd class="note"><div class="meter" role="progressbar" aria-label="Daily goal" aria-valuemin="0" aria-valuemax={goal} aria-valuenow={Math.min(done, goal)}><span style:width="{Math.min(done / goal, 1) * 100}%"></span></div>
            {done >= goal ? 'Goal reached' : `${goal - done} to go`}</dd>
        {:else}<dd class="note"><a href="/settings">Set a daily goal</a></dd>{/if}
      </div>
      <div><dt><Icon name="week" size={16} />This week</dt><dd>{thisWeek}</dd><dd class="note">{comparison}</dd></div>
      <div><dt><Icon name="streak" size={16} />Streak</dt><dd>{inARow}<small>{inARow === 1 ? 'day' : 'days'}</small></dd><dd class="note">{streakText}</dd></div>
      <div><dt><Icon name="trophy" size={16} />All time</dt><dd>{stats.total.toLocaleString()}</dd><dd class="note">{open.length} open{overdue ? `, ${overdue} overdue` : ''}</dd></div>
    </dl>

    {#if stats.total}
      <div class="ranges" role="group" aria-label="Period">
        {#each Object.entries(RANGES) as [key, { name }] (key)}
          <button type="button" aria-pressed={range.value === key} onclick={() => (range.value = key as keyof typeof RANGES)}>{name}</button>
        {/each}
      </div>
      <section>
        <h2>Completed per {unit}</h2>
        <p class="small muted">{inRange.length} in total{active > 1 ? `, ${(inRange.length / active).toLocaleString(undefined, { maximumFractionDigits: 1 })} a day on average` : ''}</p>
        <Columns {columns} title="Completed tasks per {unit}" unit="completed" target={unit === 'day' && goal ? { name: 'Goal', value: goal } : undefined} />
      </section>
      <section>
        <h2>Past year</h2>
        {#if busiest !== null}<p class="small muted">Most gets done on {DAY_NAMES[busiest]}s</p>{/if}
        <Heatmap counts={byDay} title="Completed tasks per day" unit="completed" />
      </section>
      {#if projects.length}
        <section>
          <h2>By project</h2>
          <ul>
            {#each projects as { id, name, value, color: dot } (id)}
              <li title="{name}: {value}">
                <span class="name"><span class="dot" style:background={color(dot)}></span><span class="truncate">{name}</span></span>
                <span class="track"><span class="bar" style:width="calc((100% - 44px) * {value / projects.reduce((most, { value }) => Math.max(most, value), 1)})"></span>{value}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {:else}
      <Empty icon="chart" title="Nothing to count yet" text="Complete a task and it shows up here." />
    {/if}
  {:else if failed}
    <Empty icon="chart" title="Not available offline yet" text="Statistics show up here after opening this page once with a connection." />
  {:else}
    <Loading />
  {/if}
</div>

<style>
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(145px, 1fr)); gap: 22px 28px; margin: 4px 0 34px; }
  dt { display: flex; align-items: center; gap: 6px; font-size: 13.5px; color: var(--muted); }
  dd { margin: 0; font-size: 34px; font-weight: 650; line-height: 1.25; letter-spacing: -0.02em; }
  dd small { margin-left: 6px; font-size: 15px; font-weight: 400; letter-spacing: 0; color: var(--muted); }
  .tiles .note { font-weight: 400; line-height: inherit; letter-spacing: 0; font-size: 13px; color: var(--muted); }
  .meter { height: 6px; margin: 4px 0 5px; border-radius: 3px; background: var(--accent-soft); overflow: hidden; }
  .meter span { display: block; height: 100%; border-radius: 3px; background: var(--accent); transition: width 0.3s; }
  .ranges { display: inline-flex; gap: 2px; padding: 3px; margin-bottom: 22px; border-radius: 9px; background: var(--bg-hover); }
  .ranges button { padding: 5px 13px; border-radius: 7px; font-size: 14px; }
  .ranges [aria-pressed='true'] { background: var(--bg-chosen); font-weight: 600; box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  section { margin-bottom: 38px; }
  h2 { font-size: 17px; }
  ul { margin-top: 10px; }
  li { display: grid; grid-template-columns: minmax(90px, 200px) 1fr; align-items: center; gap: 14px; padding: 5px 0; }
  .name { display: flex; align-items: center; gap: 9px; min-width: 0; }
  .track { display: flex; align-items: center; gap: 8px; min-width: 0; font-size: 14px; }
  .bar { height: 14px; min-width: 3px; border-radius: 0 4px 4px 0; background: var(--accent); }
</style>
