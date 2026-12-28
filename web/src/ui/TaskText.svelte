<script lang="ts">
  // The name of a task, in which details can be typed too. Recognized words are
  // drawn as labels, and names of projects and such are suggested.
  import { flushSync } from 'svelte'
  import type { Match, Parsed } from '../lib/quickadd'
  import { activeProjects, allLabels, membersOf, sectionsOf } from '../lib/store.svelte'
  import { priorityColor } from '../lib/theme.svelte'

  interface Props {
    value: string
    /** Words that the user doesn't want to be recognized. */
    ignored: string[]
    /** What is recognized in the text. */
    parsed: Parsed
    /** Where to suggest sections and people from. */
    projectId: string
    /** Subtasks are always in the project of their parent. */
    subtask?: boolean
    placeholder?: string
    autofocus?: boolean
    onsubmit: () => void
    onpaste?: (event: ClipboardEvent) => void
    onfocus?: () => void
    onblur?: () => void
  }
  let {
    value = $bindable(), ignored = $bindable(), parsed, projectId, subtask = false, placeholder, autofocus = false, onsubmit, onpaste, onfocus, onblur,
  }: Props = $props()

  let input: HTMLTextAreaElement
  export const focus = () => input.focus()
  export const blur = () => input.blur()

  // Suggestions for the word at the cursor.

  let caret = $state(0)
  let active = $state(0)
  let hidden = $state('')
  const word = $derived(/(?:^|\s)([#@+/][^\s#@+/]*)$/.exec(value.slice(0, caret))?.[1] ?? '')
  const suggestions = $derived.by(() => {
    if (!word || word === hidden) return []
    const names = {
      '#': () => (subtask ? [] : activeProjects().map(({ name }) => name)),
      '@': allLabels,
      '+': () => membersOf(projectId).map(({ name }) => name),
      '/': () => (subtask ? [] : sectionsOf(projectId).map(({ name }) => name)),
    }[word[0]]!()
    const query = word.slice(1).toLowerCase()
    return names.filter((name) => name.toLowerCase().includes(query) && name.toLowerCase() !== query).slice(0, 7)
  })
  $effect(() => {
    void word
    active = 0
  })

  function accept(name: string) {
    const before = `${value.slice(0, caret - word.length)}${word[0]}${name} `
    value = before + value.slice(caret)
    hidden = ''
    // Right away, or the caret would jump while typing on.
    flushSync()
    input.focus()
    input.setSelectionRange(before.length, before.length)
    caret = before.length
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
    if (event.key === 'Enter') {
      event.preventDefault()
      onsubmit()
    }
  }

  const track = () => (caret = input.selectionStart)

  // The text cut up in pieces, to draw recognized words as labels.
  const pieces = $derived.by(() => {
    const pieces: { text: string; match?: Match }[] = []
    let end = 0
    for (const match of parsed.matches) {
      pieces.push({ text: value.slice(end, match.start) }, { text: match.text, match })
      end = match.end
    }
    return [...pieces, { text: value.slice(end) }]
  })

  /** Clicking a recognized word makes it plain text, or the other way around. */
  function onclick() {
    track()
    if (input.selectionEnd !== caret) return
    const within = (start: number, length: number) => start < caret && caret < start + length
    const match = parsed.matches.find(({ start, text }) => within(start, text.length))
    if (match) {
      ignored = [...ignored, match.text.toLowerCase()]
      return
    }
    ignored = ignored.filter((word) => {
      const near = value.toLowerCase().indexOf(word, Math.max(0, caret - word.length))
      return near < 0 || !within(near, word.length)
    })
  }
</script>

<div class="text">
  <!-- Shows the text, as a text field can't style parts of it. -->
  <div class="shown" aria-hidden="true">{#each pieces as { text, match }}{#if match}<mark style:--color={match.kind === 'priority' ? priorityColor(parsed.priority ?? 4) : undefined}>{text}</mark>{:else}{text}{/if}{/each}&#8203;</div>
  <textarea rows="1" maxlength="2000" data-autofocus={autofocus || undefined} bind:this={input} bind:value {placeholder} aria-label="Task name"
    {onkeydown} {onpaste} {onfocus} {onblur} {onclick} oninput={track} onkeyup={track}
    {@attach (element) => { if (autofocus) element.focus() }}></textarea>
  {#if suggestions.length}
    <div class="menu suggestions" role="listbox">
      {#each suggestions as name, i (name)}
        <button type="button" role="option" aria-selected={i === active} class={{ active: i === active }}
          onmousedown={(event) => { event.preventDefault(); accept(name) }}>
          <span class="muted">{word[0]}</span>{name}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .text { position: relative; display: grid; width: 100%; min-width: 0; }
  .shown, textarea { grid-area: 1 / 1; min-width: 0; font: inherit; white-space: pre-wrap; overflow-wrap: break-word; }
  textarea {
    position: relative; display: block; width: 100%; height: 100%; padding: 0; border: 0; background: none; outline: none; resize: none; overflow: hidden;
    field-sizing: content; font-size: inherit !important; color: transparent; caret-color: var(--text);
  }
  textarea::placeholder { color: var(--muted); font-weight: 400; }
  textarea::selection { background: color-mix(in srgb, var(--accent) 30%, transparent); }
  /* Drawn around the word without taking space, to stay aligned with the field. */
  mark {
    --color: var(--accent);
    --tint: color-mix(in srgb, var(--color) 17%, transparent);
    color: var(--color); background: var(--tint); box-shadow: 0 0 0 1.5px var(--tint); border-radius: 3px;
    box-decoration-break: clone; -webkit-box-decoration-break: clone;
  }
  .suggestions { position: absolute; z-index: 5; top: calc(100% + 6px); left: -4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; box-shadow: var(--shadow); font-size: 14px; font-weight: 400; line-height: 1.45; }
  .suggestions button { gap: 3px; }
</style>
