<script lang="ts">
  // The name of a task, in which details can be typed too. Recognized words are
  // drawn as labels, and names of projects and such are suggested.
  import Inline from './Inline.svelte'
  import { fold } from '../lib/fold'
  import { tick } from 'svelte'
  import { flushSync } from 'svelte'
  import { moveIgnored, type Ignored, type Match, type Parsed } from '../lib/quickadd'
  import { hasMarks, nameOf, styles } from '../lib/prose'
  import { search, suggestTasks, waitOptions } from '../lib/suggest'
  import type { Task } from '../lib/types'
  import { addDays, format, weekday } from '../lib/dates'
  import { activeProjects, allLabels, membersOf, project, sectionsOf, store } from '../lib/store.svelte'
  import { announce } from '../lib/toasts.svelte'
  import { priorityColor } from '../lib/theme.svelte'

  interface Props {
    value: string
    /** Pieces of the text that the user doesn't want to be recognized. */
    ignored: Ignored[]
    /** What is recognized in the text. */
    parsed: Parsed
    /** Where to suggest sections and people from. */
    projectId: string
    /** Subtasks are always in the project of their parent. */
    subtask?: boolean
    /** Suggests other tasks after `&`, and what to wait for. The task that this is, if it's there already. */
    refers?: { self?: string; parent?: string | null; waiting: boolean }
    placeholder?: string
    autofocus?: boolean
    /** What it is now, with links and such. To see as long as it isn't being changed. */
    shown?: string
    onsubmit: () => void
    /** Pressing the arrow down on the last line. */
    onleave?: () => void
    onpaste?: (event: ClipboardEvent) => void
    onfocus?: () => void
    onblur?: () => void
  }
  let {
    value = $bindable(), ignored = $bindable(), parsed, projectId, subtask = false, refers, placeholder, autofocus = false, shown: named, onsubmit, onleave, onpaste, onfocus, onblur,
  }: Props = $props()

  let input: HTMLTextAreaElement
  const listId = $props.id()
  let editing = $state(false)
  const marked = $derived(named !== undefined && !editing && hasMarks(named))
  export const focus = () => input.focus()
  export function focusEnd() {
    input.focus()
    input.setSelectionRange(input.value.length, input.value.length)
  }
  export const blur = () => input.blur()

  function edit(next: string, at: number) {
    ignored = moveIgnored(ignored, value, next, at)
    value = next
  }

  // Suggestions for the word at the cursor.

  let caret = $state(0)
  let active = $state(0)
  let hidden = $state('')
  interface Suggestion {
    key: string
    label: string
    /** What goes in front of it. */
    mark?: string
    hint?: string
    /** What takes the place of `word`. */
    insert?: string
  }
  /** What to wait for, after saying so. It can have spaces. */
  const wait = $derived(refers?.waiting ? /(?:^|\s)((?:wait|hide)\s+(?:until|till))(\s+&?[^&]{0,80})?$/i.exec(value.slice(0, caret)) : null)
  const word = $derived.by(() => {
    const before = value.slice(0, caret)
    if (wait) return wait[2] ?? ' '
    return /(?:^|\s)([#@+/][^\s#@+/]*)$/.exec(before)?.[1] ?? (refers ? (/(?:^|\s)(&(?:[^\s&][^&]{0,80})?)$/.exec(before)?.[1] ?? '') : '')
  })
  /** How much of the text that is. Right after “until”, there is no space yet. */
  const length = $derived(wait && !wait[2] ? 0 : word.length)
  /** It means something already, or was there before. */
  const settled = $derived.by(() => {
    const start = caret - length, end = caret - (word.length - word.trimEnd().length)
    return [...parsed.matches, ...ignored].some((range) => range.end > start + 1 && range.start < end && range.end >= Math.min(end, start + 2))
  })
  const suggested = (task: Task, before = ''): Suggestion => ({
    key: task.id, label: nameOf(task), mark: '&', insert: `${before}&${nameOf(task)} `, hint: task.project_id === projectId ? undefined : project(task.project_id)?.name,
  })
  const isWaiting = $derived(!!wait)
  const options = $derived(isWaiting ? waitOptions(projectId, refers!.self, refers!.parent) : [])
  /** Other tasks. */
  const found = $derived.by(() => {
    if (!word || word === hidden || settled) return
    return wait ? search(options, word.trim().replace(/^&/, ''), projectId) : word[0] === '&' ? suggestTasks(word.slice(1), projectId, refers!.self) : undefined
  })
  const suggestions = $derived.by((): Suggestion[] => {
    if (!word || word === hidden) return []
    if (wait) {
      if (settled) return []
      const query = word.trim().replace(/^&/, '')
      const days = word.includes('&') ? [] : [{ label: 'Tomorrow', date: addDays(store.today, 1) }, { label: 'Next week', date: addDays(store.today, 7 - weekday(store.today)) }]
      return [
        ...days.filter(({ label }) => fold(label).includes(fold(query))).map(({ label, date }) => ({ key: label, label, hint: format(date, { weekday: 'short', day: 'numeric', month: 'short' }), insert: ` ${label.toLowerCase()} ` })),
        ...(query || word.includes('&') ? [] : [{ key: 'pick', label: 'Pick a date…' }]),
        ...found!.tasks.map((task) => suggested(task, ' ')),
      ]
    }
    if (word[0] === '&') {
      if (settled) return []
      return found!.tasks.map((task) => suggested(task))
    }
    const names = {
      '#': () => (subtask ? [] : activeProjects().map(({ name }) => name)),
      '@': allLabels,
      '+': () => membersOf(projectId).map(({ name }) => name),
      '/': () => (subtask ? [] : sectionsOf(projectId).map(({ name }) => name)),
    }[word[0]]!()
    const query = word.slice(1).toLowerCase()
    // Only the name is filled in, so twice the same one is no choice.
    return [...new Set(names)].filter((name) => fold(name).includes(fold(query)) && name.toLowerCase() !== query).slice(0, 50).map((name) => ({ key: name, label: name, mark: word[0], insert: `${word[0]}${name} ` }))
  })
  $effect(() => {
    void word
    active = 0
  })

  let picker = $state<HTMLInputElement>()
  /** Such as “jan 18”, with the year if it isn't the first one to come. */
  function onpick() {
    const date = picker?.value
    if (!date || date <= store.today) return
    const day = `${['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'][Number(date.slice(5, 7)) - 1]} ${Number(date.slice(8))}`
    const near = date < `${Number(store.today.slice(0, 4)) + 1}${store.today.slice(4)}`
    insert(` ${day}${near ? '' : ` ${date.slice(0, 4)}`} `)
  }
  function accept({ insert: text }: Suggestion) {
    if (text) return insert(text)
    picker!.value = ''
    picker!.showPicker()
  }
  function insert(text: string) {
    const before = value.slice(0, caret - length) + text
    edit(before + value.slice(caret), before.length)
    hidden = ''
    // Right away, or the caret would jump while typing on.
    flushSync()
    input.focus()
    input.setSelectionRange(before.length, before.length)
    caret = before.length
  }

  /** Whether there is no line below the cursor, also where a long name wraps. */
  function onLastLine() {
    if (input.selectionStart !== input.selectionEnd) return false
    const walker = document.createTreeWalker(shown, NodeFilter.SHOW_TEXT)
    const range = document.createRange()
    let left = input.selectionEnd
    let node = walker.nextNode() as Text | null
    while (node && left >= node.length) {
      left -= node.length
      node = walker.nextNode() as Text | null
    }
    if (!node) return true
    range.setStart(node, left)
    range.setEnd(node, left + 1)
    const { bottom } = range.getBoundingClientRect()
    range.selectNodeContents(shown)
    return [...range.getClientRects()].every((rect) => rect.top < bottom)
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return
    if (suggestions.length) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        active = (active + (event.key === 'ArrowDown' ? 1 : -1) + suggestions.length) % suggestions.length
        event.preventDefault()
        return
      }
      if (event.key === 'Enter' || event.key === 'Tab') {
        accept(suggestions[active])
        event.preventDefault()
        return
      }
      if (event.key === 'Escape') {
        hidden = word
        event.preventDefault()
        event.stopPropagation()
        return
      }
    }
    if (event.key === 'ArrowDown' && onleave && !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey && onLastLine()) {
      event.preventDefault()
      onleave()
      return
    }
    if (event.key === ' ' && event.ctrlKey) {
      // The same as clicking the word that the cursor is in, or right behind.
      track()
      let end = 0
      const piece = pieces.find((piece) => (end += piece.text.length) >= caret && (piece.match || piece.plain) && end - piece.text.length <= caret)
      if (toggle(piece)) event.preventDefault()
      return
    }
    if (event.key === 'Enter') {
      event.preventDefault()
      onsubmit()
    }
  }

  /** Show the suggestions below the text, or above it when there is more room. */
  function show(list: HTMLElement) {
    list.showPopover()
    const place = () => {
      if (!list.isConnected) return
      const { top, bottom, left } = input.getBoundingClientRect()
      // Some keyboards on screen cover the page, others make it smaller.
      const keyboard = parseFloat(getComputedStyle(document.body).getPropertyValue('--keyboard')) || 0
      const below = innerHeight - keyboard - bottom - 14
      const above = top - 14
      const up = below < Math.min(list.scrollHeight + 2, 240) && above > below
      list.style.maxHeight = `${Math.min(up ? above : below, 420)}px`
      list.style.top = up ? 'auto' : `${bottom + 6}px`
      list.style.bottom = up ? `${innerHeight - top + 6}px` : 'auto'
      list.style.left = `${Math.max(8, Math.min(left - 4, innerWidth - list.offsetWidth - 8))}px`
    }
    place()
    // Not right away, as this changes its size too.
    const observer = new ResizeObserver(() => requestAnimationFrame(place))
    observer.observe(input)
    observer.observe(list)
    // Not when the list itself scrolls.
    const onscroll = (event: Event) => event.target !== list && place()
    addEventListener('scroll', onscroll, true)
    addEventListener('resize', place)
    // After what else listens to the keyboard.
    const later = () => requestAnimationFrame(place)
    visualViewport?.addEventListener('resize', later)
    return () => {
      observer.disconnect()
      visualViewport?.removeEventListener('resize', later)
      removeEventListener('scroll', onscroll, true)
      removeEventListener('resize', place)
    }
  }

  const track = () => (caret = input.selectionStart)

  type Piece = { text: string; match?: Match; plain?: Ignored }
  // The text cut up in pieces, to draw recognized words as labels.
  const pieces = $derived.by(() => {
    const pieces: Piece[] = []
    let end = 0
    const words = [...parsed.matches.map((match) => ({ ...match, match })), ...ignored.filter(({ fixed }) => !fixed).map((plain) => ({ ...plain, plain }))]
    for (const { start, end: to, ...word } of words.sort((a, b) => a.start - b.start)) {
      if (start < end) continue
      pieces.push({ text: value.slice(end, start) }, { ...word, text: value.slice(start, to) })
      end = to
    }
    return [...pieces, { text: value.slice(end) }]
  })

  let shown: HTMLElement
  /**
   * Clicking a recognized word makes it plain text, so that one before it can
   * take over. Clicking that again takes it back.
   */
  function onclick({ clientX, clientY }: MouseEvent) {
    track()
    if (input.selectionEnd !== caret) return
    // By where it is on screen, as a tap may put the cursor next to the word.
    const hit = [...shown.querySelectorAll<HTMLElement>('[data-piece]')].find((element) =>
      [...element.getClientRects()].some(({ left, right, top, bottom }) => left <= clientX && clientX <= right && top <= clientY && clientY <= bottom),
    )
    toggle(pieces[Number(hit?.dataset.piece ?? -1)])
  }
  /** Returns whether that did something. */
  function toggle({ match, plain, text }: Piece = { text: '' }) {
    if (match) ignored = [...ignored.filter(({ start, end }) => start < match.start || end > match.end), { start: match.start, end: match.end }]
    else if (plain) ignored = ignored.filter((range) => range !== plain)
    else return false
    announce(match ? `“${text}” is plain text now` : `“${text}” means something again`)
    return true
  }
</script>

<!-- Already while adding a task, or text would jump at the first label. -->
<div class={['text task-text', { roomy: autofocus || parsed.matches.length }]}>
  <!-- Shows the text, as a text field can't style parts of it. -->
  <div class={['shown', { above: marked }]} aria-hidden={!marked} bind:this={shown}>{#if marked}<Inline text={named!} name />{:else}{#each pieces as { text, match, plain }, i}{#if match}<mark data-piece={i} style:--color={match.kind === 'priority' ? priorityColor(parsed.priority ?? 4) : undefined}>{text}</mark>{:else if plain}<span data-piece={i}>{text}</span>{:else}{text}{/if}{/each}{/if}&#8203;</div>
  <textarea rows="1" maxlength="2000" enterkeyhint="done" data-autofocus={autofocus || undefined} bind:this={input} bind:value={() => value, (next) => edit(next, input.selectionEnd)} {placeholder} aria-label="Task name"
    aria-autocomplete="list" aria-controls={suggestions.length ? listId : undefined} aria-activedescendant={suggestions.length ? `${listId}-${active}` : undefined}
    {onkeydown} {onpaste} onfocus={() => { editing = true; onfocus?.() }} onblur={() => { editing = false; onblur?.() }} {onclick} oninput={track} onkeyup={track}
    {@attach styles}
    {@attach (element) => {
      if (!autofocus) return
      element.focus()
      // Safari starts in front of what is there already, which is only filled in after this.
      void tick().then(() => element.setSelectionRange(element.value.length, element.value.length))
    }}></textarea>
  {#if suggestions.length}
    <!-- On top of everything, as a dialog around this would cut it off. -->
    <div class="menu suggestions" id={listId} role="listbox" aria-label="Suggestions" popover="manual" ontoggle={(event) => { if (event.newState === 'closed') hidden = word }} {@attach show}>
      {#each suggestions as suggestion, i (suggestion.key)}
        <button type="button" role="option" id="{listId}-{i}" tabindex="-1" aria-selected={i === active} class={{ active: i === active }} {@attach (element) => { if (i === active) element.scrollIntoView({ block: 'nearest' }) }}
          onmousedown={(event) => { event.preventDefault(); accept(suggestion) }}>
          {#if suggestion.mark}<span class="muted">{suggestion.mark}</span>{/if}<span class="label">{suggestion.label}</span>{#if suggestion.hint}<span class="small muted hint">{suggestion.hint}</span>{/if}
        </button>
      {/each}
      {#if found?.more}<p class="small muted more">And {found.more} more. Type to find them.</p>{/if}
    </div>
  {/if}
  {#if wait}<input class="picker" type="date" tabindex="-1" aria-hidden="true" min={addDays(store.today, 1)} bind:this={picker} onchange={onpick} />{/if}
</div>

<style>
  .text { position: relative; display: grid; width: 100%; min-width: 0; }
  .shown, textarea { grid-area: 1 / 1; min-width: 0; font: inherit; white-space: pre-wrap; overflow-wrap: break-word; }
  /* Makes room for the space around labels. */
  .roomy { word-spacing: 0.2em; }
  textarea { word-spacing: inherit; }
  textarea {
    position: relative; display: block; width: 100%; height: 100%; padding: 0; border: 0; background: none; outline: none; resize: none; overflow: hidden;
    field-sizing: content; font-size: inherit !important; color: transparent; caret-color: var(--text);
  }
  /* Only the links are in the way of the field, to click on. */
  .above { position: relative; z-index: 1; pointer-events: none; }
  .above :global(a) { pointer-events: auto; }
  textarea::placeholder { color: var(--muted); font-weight: 400; }
  textarea::selection { background: color-mix(in srgb, var(--accent) 30%, transparent); }
  /* Drawn around the word without taking space, to stay aligned with the field. */
  mark {
    --color: var(--accent);
    --tint: color-mix(in srgb, var(--color) 17%, transparent);
    color: color-mix(in srgb, var(--color) 60%, var(--text)); background: var(--tint); box-shadow: -3px 0 var(--tint), 3px 0 var(--tint); border-radius: 4px;
    box-decoration-break: clone; -webkit-box-decoration-break: clone;
  }
  .suggestions { position: fixed; inset: auto; margin: 0; max-width: min(340px, calc(100vw - 16px)); overflow: auto; overscroll-behavior: contain; color: var(--text); word-spacing: normal; background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; box-shadow: var(--shadow); font-size: 14px; font-weight: 400; line-height: 1.45; }
  .suggestions button { gap: 3px; }
  .more { padding: 5px 9px; }
  .label { overflow: hidden; text-overflow: ellipsis; }
  .hint { margin-left: auto; padding-left: 14px; flex: none; }
  .picker { position: absolute; left: 0; bottom: 0; width: 1px; height: 1px; opacity: 0; pointer-events: none; border: 0; padding: 0; }
</style>
