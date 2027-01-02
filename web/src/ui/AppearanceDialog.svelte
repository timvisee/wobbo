<script lang="ts">
  // Everything about the look that goes beyond the theme and accent.
  import { onDestroy } from 'svelte'
  import { cleanLook, COLOR_NAMES, FONTS, PRESETS, SIGNAL_NAMES, SIGNAL_SETS, problems, shownColors, shownSignals, type ColorKey, type Look, type Mode, type SignalKey } from '../lib/appearance'
  import { currentMode, preview, savedLook, usualMode } from '../lib/appearance.svelte'
  import { settings, updateSettings } from '../lib/settings.svelte'
  import { toast } from '../lib/toasts.svelte'
  import AppearancePreview from './AppearancePreview.svelte'
  import Icon from './Icon.svelte'

  const HINTS: Record<ColorKey, string> = {
    background: 'Dialogs and lines follow it', sidebar: '', tasks: 'Behind each task in lists and on boards', text: '', accent: 'Instead of the color in the settings',
  }
  const saved = $derived(savedLook())
  const look = $derived(preview.look ?? saved)
  const mode = $derived(currentMode())
  const other = $derived<Mode>(mode === 'light' ? 'dark' : 'light')
  const accent = $derived(settings().accent)
  const shown = $derived(shownColors(look, mode, accent))
  const signals = $derived(shownSignals(look, mode, accent))
  const withSignal = (key: SignalKey, color: string | undefined): Look => ({ ...look, signals: { ...look.signals, [key]: color } })
  /** Which colors are chosen together. */
  const set = $derived(look.signals ? Object.entries(SIGNAL_SETS).find(([, colors]) => JSON.stringify(cleanLook({ signals: colors }).signals) === JSON.stringify(cleanLook(look).signals))?.[0] : 'Normal')
  const changed = $derived(Object.keys(saved).length > 0)

  /** What it was before each change made here. */
  let history = $state.raw<Look[]>([])
  function save(next: Look) {
    preview.look = undefined
    const clean = cleanLook(next)
    if (JSON.stringify(clean) === JSON.stringify(saved)) return
    history = [...history, saved]
    updateSettings({ look: clean })
  }
  /** As the button goes away. */
  const toColor = (key: string) => document.getElementById(`look-${key}`)?.focus()
  function undo() {
    preview.look = undefined
    updateSettings({ look: history.at(-1)! })
    history = history.slice(0, -1)
  }
  const withColor = (key: ColorKey, color: string | undefined): Look => ({ ...look, [mode]: { ...look[mode], [key]: color } })
  /** Also what the other mode has, as this follows it otherwise. */
  const without = (key: ColorKey): Look => ({ ...look, light: { ...look.light, [key]: undefined }, dark: { ...look.dark, [key]: undefined } })
  onDestroy(() => {
    preview.look = undefined
    preview.mode = undefined
  })

  const text = $derived(changed ? JSON.stringify(saved) : '')
  function paste(event: Event & { currentTarget: HTMLInputElement }) {
    const input = event.currentTarget
    try {
      const next = cleanLook(JSON.parse(input.value))
      if (!Object.keys(next).length) throw new Error()
      save(next)
      toast('Look applied')
    } catch {
      toast('That isn’t the text of a look', { error: true })
    }
    input.value = text
  }
  const option = (key: 'font' | 'size', value: string) => save({ ...look, [key]: value })
</script>

{#snippet choices(title: string, key: 'density' | 'corners' | 'style', options: [string, string][])}
  <div class="setting">
    <strong id="look-{key}">{title}</strong>
    <div class="choices" role="radiogroup" aria-labelledby="look-{key}">
      {#each options as [value, name] (value)}
        <label><input type="radio" name="look-{key}" checked={(look[key] ?? '') === value} onchange={() => save({ ...look, [key]: value || undefined })} />{name}</label>
      {/each}
    </div>
  </div>
{/snippet}

<div class="both">
<div class="options">

  <div class="presets" role="group" aria-label="Ready-made looks">
    {#each Object.entries(PRESETS) as [name, preset] (name)}
      {const colors = $derived(shownColors(preset, mode, accent))}
      <button type="button" style:background="linear-gradient(90deg, {colors.sidebar} 30%, {colors.background} 30%)" style:color={colors.text} style:font-family={FONTS[preset.font ?? 'system'].stack}
        aria-pressed={JSON.stringify(cleanLook(preset)) === text} onclick={() => save(preset)}>
        <i style:background={colors.accent}></i>{name}
      </button>
    {/each}
  </div>

  <div class="setting">
    <div><strong id="look-mode">Colors for</strong><p class="muted small">{mode === usualMode() ? `Colors you don’t choose for ${other} mode follow these` : `Showing ${mode} mode until you close this`}</p></div>
    <div class="choices" role="radiogroup" aria-labelledby="look-mode">
      {#each [['light', 'Light'], ['dark', 'Dark']] as [value, name] (value)}
        <label><input type="radio" name="look-mode" checked={mode === value} onchange={() => { preview.look = undefined; preview.mode = value === usualMode() ? undefined : (value as Mode) }} />{name}</label>
      {/each}
    </div>
  </div>
  {#each Object.entries(COLOR_NAMES) as [name, title] (name)}
    {const key = $derived(name as ColorKey)}
    {const chosen = $derived(look[mode]?.[key])}
    {const follows = $derived(!chosen && look[other]?.[key])}
    <div class="setting">
      <div><strong>{title}</strong>{#if follows || HINTS[key]}<p class="muted small">{follows ? `Follows ${other} mode` : HINTS[key]}</p>{/if}</div>
      <div class="row">
        {#if chosen || follows}
          <button type="button" class="link small" aria-label="Back to normal: {title}" onclick={() => { save(without(key)); toColor(key) }}>Back to normal</button>
        {/if}
        <input type="color" id="look-{key}" class={{ chosen }} aria-label="{title} color" value={shown[key]}
          oninput={(event) => (preview.look = withColor(key, event.currentTarget.value))}
          onchange={(event) => save(withColor(key, event.currentTarget.value))} onblur={() => (preview.look = undefined)} />
      </div>
    </div>
  {/each}
  <div role="status">
    {#each problems(look, mode, accent) as problem (problem.key)}
      <div class="problem">
        <p>{problem.key === 'text' ? 'This text color' : 'This accent color'} is hard to read on this background{problem.replaced ? ', so a clearer shade is shown instead' : ''}.</p>
        <button type="button" onclick={() => { save(withColor(problem.key, problem.fix)); toColor(problem.key) }}>Use a clearer shade</button>
      </div>
    {/each}
  </div>

  <div class="block">
    <strong id="look-signals">Priorities and dates</strong>
    <div class="sets" role="radiogroup" aria-labelledby="look-signals">
      {#each [['Normal', undefined], ...Object.entries(SIGNAL_SETS)] as const as [name, colors] (name)}
        {const shown = $derived(shownSignals({ ...look, signals: colors }, mode, accent))}
        <label><input type="radio" name="look-signals" checked={set === name} onchange={() => save({ ...look, signals: colors })} />
          <span class="dots">{#each Object.keys(SIGNAL_NAMES) as key (key)}<i style:background={shown[key as SignalKey]}></i>{/each}</span>{name}</label>
      {/each}
    </div>
    <div class="signals">
      {#each Object.entries(SIGNAL_NAMES) as [name, title] (name)}
        {const key = $derived(name as SignalKey)}
        <div>
          <label style:color={signals[key]}><Icon name={key.startsWith('p') ? 'flag' : 'calendar'} size={16} fill={key.startsWith('p')} /><span>{title}</span>
            <input type="color" id="look-{key}" class={{ chosen: look.signals?.[key] }} aria-label="{title} color" value={signals[key]}
              oninput={(event) => (preview.look = withSignal(key, event.currentTarget.value))}
              onchange={(event) => save(withSignal(key, event.currentTarget.value))} onblur={() => (preview.look = undefined)} /></label>
          {#if look.signals?.[key]}<button type="button" class="icon-btn" title="Back to normal" aria-label="Back to normal: {title}" onclick={() => { save(withSignal(key, undefined)); toColor(key) }}><Icon name="close" size={15} /></button>{:else}<span class="gone"></span>{/if}
        </div>
      {/each}
    </div>
    <p class="muted small">The same in light and dark mode, in a shade that is easy to read.</p>
  </div>
  <div class="block">
    <strong id="look-font">Font</strong>
    <div class="fonts" role="radiogroup" aria-labelledby="look-font">
      {#each Object.entries(FONTS) as [value, font] (value)}
        <label style:font-family={font.stack}><input type="radio" name="look-font" checked={(look.font ?? 'system') === value} onchange={() => option('font', value)} /><b>{font.name}</b><span class="muted small">{font.kind}</span></label>
      {/each}
    </div>
  </div>
  <label class="setting">
    <strong>Text size</strong>
    <select class="field" value={look.size ?? 'normal'} onchange={(event) => option('size', event.currentTarget.value)}>
      <option value="small">Small</option><option value="normal">Normal</option><option value="large">Large</option><option value="larger">Larger</option><option value="largest">Largest</option>
    </select>
  </label>
  {@render choices('Tasks in lists', 'style', [['', 'Lines'], ['plain', 'Plain'], ['cards', 'Cards']])}
  {@render choices('Spacing', 'density', [['compact', 'Compact'], ['', 'Normal'], ['roomy', 'Roomy']])}
  {@render choices('Corners', 'corners', [['square', 'Square'], ['', 'Normal'], ['round', 'Round']])}

  <label class="setting">
    <span><strong>Share this look</strong><span class="muted small">Copy this text, or paste that of someone else</span></span>
    <input class="field" value={text} placeholder="Paste a look here" spellcheck="false" autocomplete="off" onfocus={(event) => event.currentTarget.select()} onchange={paste} />
  </label>
  <div class="row buttons">
    <button type="button" class="btn" disabled={!history.length} onclick={undo}>Undo</button>
    <button type="button" class="btn" disabled={!changed} onclick={() => save({})}>Everything back to normal</button>
  </div>
</div>
<div class="sample"><AppearancePreview /></div>
</div>

<style>
  .both { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr); gap: 26px; padding: 8px 18px 18px; }
  .sample { position: sticky; top: 58px; align-self: start; }
  .block { padding: 12px 0; border-bottom: 1px solid var(--line-soft); }
  .block strong { font-weight: 500; }
  .fonts { display: grid; grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); gap: 7px; margin-top: 8px; }
  .fonts label { display: grid; padding: 7px 10px; border: 1px solid var(--line); border-radius: 9px; line-height: 1.35; cursor: pointer; }
  .fonts label:hover { border-color: var(--p4); }
  .fonts label:has(:checked) { border-color: var(--accent); background: var(--accent-soft); }
  .fonts label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .fonts input { position: absolute; opacity: 0; pointer-events: none; }
  .fonts b { font-weight: 600; }
  .sets { display: flex; flex-wrap: wrap; gap: 7px; margin: 8px 0 10px; }
  .sets label { display: grid; gap: 5px; padding: 8px 11px 6px; border: 1px solid var(--line); border-radius: 9px; font-size: 13.5px; cursor: pointer; }
  .sets label:hover { border-color: var(--p4); }
  .sets label:has(:checked) { border-color: var(--accent); background: var(--accent-soft); }
  .sets label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .sets input { position: absolute; opacity: 0; pointer-events: none; }
  .dots { display: flex; gap: 4px; }
  .dots i { width: 11px; height: 11px; border-radius: 50%; }
  .signals { display: grid; grid-template-columns: repeat(auto-fill, minmax(178px, 1fr)); gap: 4px 22px; margin-bottom: 6px; }
  .signals > div { display: flex; align-items: center; gap: 4px; min-height: 42px; }
  .signals .icon-btn, .gone { width: 28px; flex: none; }
  .signals label { display: flex; align-items: center; gap: 8px; flex: 1; font-weight: 600; cursor: pointer; }
  .signals label span { flex: 1; }
  .presets { display: grid; grid-template-columns: repeat(auto-fill, minmax(116px, 1fr)); gap: 9px; padding: 2px 0 14px; }
  .presets button { display: flex; flex-direction: column; align-items: flex-end; justify-content: space-between; height: 66px; padding: 9px 10px 7px; border: 1px solid var(--line); border-radius: 10px; font-size: 13px; font-weight: 600; text-align: right; }
  .presets button:hover { border-color: var(--p4); }
  .presets [aria-pressed='true'] { outline: 2px solid var(--accent); outline-offset: 1px; }
  .presets i { width: 14px; height: 14px; border-radius: 50%; }
  /* The same as in the rest of the settings. */
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 10px 20px; min-height: 54px; padding: 8px 0; border-bottom: 1px solid var(--line-soft); }
  .setting strong { display: block; font-weight: 500; }
  .setting .field { width: 210px; flex: none; }
  .setting .row { flex: none; gap: 14px; }
  .choices { display: flex; padding: 3px; border-radius: 9px; background: var(--bg-hover); }
  .choices label { padding: 5px 13px; border-radius: 7px; font-size: 14px; cursor: pointer; }
  .choices label:has(:checked) { background: var(--bg-chosen); font-weight: 600; box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  .choices input { position: absolute; opacity: 0; pointer-events: none; }
  .choices label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  [type='color'] { width: 46px; height: 32px; padding: 3px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg-raised); cursor: pointer; }
  [type='color'].chosen { border-color: var(--text); }
  [type='color']::-webkit-color-swatch-wrapper { padding: 0; }
  [type='color']::-webkit-color-swatch { border: 0; border-radius: 5px; }
  /* Colors of its own, as this has to be readable whatever is chosen. */
  .problem { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 14px; margin: 10px 0; padding: 10px 13px; border-radius: 9px; background: #fff1cc; color: #3d2f05; }
  .problem button { font-weight: 600; text-decoration: underline; }
  .buttons { padding-top: 14px; }
  @media (max-width: 760px) {
    .both { grid-template-columns: minmax(0, 1fr); gap: 10px; }
    .sample { order: -1; top: 50px; z-index: 1; box-shadow: 0 -8px var(--bg-raised); background: var(--bg-raised); }
    .setting:has(.choices) { flex-direction: column; align-items: flex-start; }
    .setting .field { width: 170px; }
  }
  /* When zoomed in, it would cover everything else. */
  @media (max-width: 760px) and (max-height: 560px) { .sample { position: static; } }
</style>
