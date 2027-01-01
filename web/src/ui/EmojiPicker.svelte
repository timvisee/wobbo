<script lang="ts">
  import { readEmoji, searchEmoji, type EmojiGroup } from '../lib/emoji'
  import Loading from './Loading.svelte'

  let { value, onpick }: { value?: string | null; onpick: (emoji: string) => void } = $props()

  let text = $state('')
  let groups = $state.raw<EmojiGroup[]>()
  let failed = $state(false)
  import('../lib/emoji-data').then(({ default: data }) => (groups = readEmoji(data)), () => (failed = true))

  const shown = $derived.by<EmojiGroup[]>(() => {
    if (!groups || !text.trim()) return groups ?? []
    const emoji = searchEmoji(groups, text).slice(0, 120)
    return emoji.length ? [{ name: 'Found', emoji }] : []
  })
  const first = $derived(shown[0]?.emoji[0]?.emoji)

  /** The arrow keys go through them as they are shown. */
  function onkeydown(event: KeyboardEvent) {
    const { key } = event
    const panel = event.currentTarget as HTMLElement
    const target = event.target as HTMLElement
    const typing = target.matches('input')
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(key) || (typing && key !== 'ArrowDown')) return
    event.preventDefault()
    const buttons = [...panel.querySelectorAll<HTMLElement>('.grid button')]
    if (typing) return buttons[0]?.focus()
    const index = buttons.indexOf(target)
    if (key === 'ArrowLeft') return buttons[index - 1]?.focus()
    if (key === 'ArrowRight') return buttons[index + 1]?.focus()
    const here = target.getBoundingClientRect()
    const ahead = key === 'ArrowDown' ? buttons.slice(index + 1) : buttons.slice(0, index).reverse()
    const row = ahead.find((button) => button.offsetTop !== target.offsetTop)?.offsetTop
    const closest = ahead.filter((button) => button.offsetTop === row).sort((a, b) => Math.abs(a.getBoundingClientRect().left - here.left) - Math.abs(b.getBoundingClientRect().left - here.left))[0]
    ;(closest ?? (key === 'ArrowUp' ? panel.querySelector('input') : undefined))?.focus()
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="picker" {onkeydown}>
  <input class="field" type="search" data-autofocus placeholder="Find an emoji" aria-label="Find an emoji" autocomplete="off" enterkeyhint="done" bind:value={text}
    onkeydown={(event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); if (text.trim() && first) onpick(first) } }} />
  <div class="all">
    {#each shown as { name, emoji: inside } (name)}
      <section aria-label={name}>
        <h3 class="small muted">{name}</h3>
        <div class="grid">
          {#each inside as { emoji, name } (emoji)}
            <button type="button" title={name} aria-label={name} aria-pressed={emoji === value} tabindex={emoji === first ? 0 : -1} onclick={() => onpick(emoji)}>{emoji}</button>
          {/each}
        </div>
      </section>
    {:else}
      {#if groups}<p class="small muted none">Nothing found. You can also paste an emoji above.</p>
      {:else if failed}<p class="small muted none">These can’t be loaded right now. You can still paste one above.</p>
      {:else}<Loading small />{/if}
    {/each}
  </div>
</div>

<style>
  .picker { width: min(324px, calc(100vw - 18px)); padding: 8px 0 0; }
  .field { display: block; width: calc(100% - 16px); margin: 0 8px 6px; }
  .all { position: relative; height: 268px; overflow-y: auto; overscroll-behavior: contain; padding: 0 8px 8px; }
  /* There are a lot of them, and only a few can be seen. */
  section { content-visibility: auto; contain-intrinsic-size: auto 500px; }
  h3 { position: sticky; top: 0; z-index: 1; padding: 5px 3px; background: var(--bg-raised); font-weight: 600; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(37px, 1fr)); }
  button { display: grid; place-items: center; height: 37px; border-radius: 8px; font-size: 22px; line-height: 1; }
  button:hover { background: var(--bg-hover); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  [aria-pressed='true'] { background: var(--accent-soft); outline: 2px solid var(--accent); outline-offset: -2px; }
  .none { padding: 12px 4px; }
  @media (hover: none) { .grid { grid-template-columns: repeat(auto-fill, minmax(44px, 1fr)); } button { height: 44px; font-size: 25px; } }
</style>
