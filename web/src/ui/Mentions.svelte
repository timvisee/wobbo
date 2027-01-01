<script lang="ts">
  // Suggests tasks after typing `&` in a field for Markdown, and puts a link there. Goes next to
  // the fields, which have `data-mentions`.
  import { nameOf } from '../lib/prose'
  import { placeOf } from '../lib/caret'
  import { linkTo } from '../lib/references'
  import { suggestTasks } from '../lib/suggest'
  import { project } from '../lib/store.svelte'
  import type { Task } from '../lib/types'

  let { projectId, self }: { projectId: string; self?: string } = $props()

  const id = $props.id()
  let field = $state.raw<HTMLTextAreaElement>()
  /** From `&` up to the cursor. */
  let typed = $state('')
  let hidden = $state('')
  let active = $state(0)
  const found = $derived(field && typed && typed !== hidden ? suggestTasks(typed.slice(1), projectId, self).tasks : [])

  function look(event: Event) {
    const target = event.target as HTMLTextAreaElement
    // A form for subtasks has its own, within that of the task.
    if (!target.matches?.('textarea[data-mentions]') || target.closest('[data-suggests]') !== event.currentTarget) return
    const { selectionStart: at, selectionEnd: end, value } = target
    const next = at === end ? (/(?:^|[\s(])(&(?:[^\s&][^\n&]{0,80})?)$/.exec(value.slice(Math.max(0, at - 90), at))?.[1] ?? '') : ''
    if (next !== typed) active = 0
    field = target
    typed = next
  }
  function close() {
    // Later, as a field can lose the focus while something else is being drawn, which would depend on this.
    queueMicrotask(() => (typed = ''))
  }
  function accept(task: Task) {
    if (!field) return
    const at = field.selectionStart
    field.setSelectionRange(at - typed.length, at)
    // The only way that keeps undo working.
    document.execCommand('insertText', false, `${linkTo({ id: task.id, name: nameOf(task) })} `)
    close()
  }
  function onkeydown(event: KeyboardEvent) {
    if (!found.length || event.isComposing || event.target !== field) return
    const { key } = event
    if (key === 'ArrowDown' || key === 'ArrowUp') active = (active + (key === 'ArrowDown' ? 1 : -1) + found.length) % found.length
    else if ((key === 'Enter' && !event.ctrlKey && !event.metaKey) || key === 'Tab') accept(found[active])
    else if (key === 'Escape') hidden = typed
    else return
    event.preventDefault()
    // Before what these keys do in the field itself.
    event.stopPropagation()
  }
  /** Before the handlers of Svelte, which listen further up. */
  const listen = (element: HTMLElement) => {
    const around = element.parentElement!
    around.setAttribute('data-suggests', '')
    const events = { input: look, click: look, keyup: look, focusout: close, keydown: onkeydown as (event: Event) => void }
    for (const [name, run] of Object.entries(events)) around.addEventListener(name, run)
    return () => { for (const [name, run] of Object.entries(events)) around.removeEventListener(name, run) }
  }
  function show(list: HTMLElement) {
    list.showPopover()
    const place = () => {
      if (!field || !list.isConnected) return
      const box = field.getBoundingClientRect()
      const at = placeOf(field, Math.max(0, field.selectionStart - typed.length))
      const top = box.top + at.top - field.scrollTop
      const keyboard = parseFloat(getComputedStyle(document.body).getPropertyValue('--keyboard')) || 0
      const below = innerHeight - keyboard - top - at.height - 14
      const up = below < Math.min(list.scrollHeight + 2, 240) && top - 14 > below
      list.style.maxHeight = `${Math.min(up ? top - 14 : below, 300)}px`
      list.style.top = up ? 'auto' : `${top + at.height + 6}px`
      list.style.bottom = up ? `${innerHeight - top + 6}px` : 'auto'
      list.style.left = `${Math.max(8, Math.min(box.left + at.left, innerWidth - list.offsetWidth - 8))}px`
    }
    place()
    const observer = new ResizeObserver(() => requestAnimationFrame(place))
    observer.observe(list)
    const onscroll = (event: Event) => event.target !== list && place()
    addEventListener('scroll', onscroll, true)
    addEventListener('resize', place)
    return () => {
      observer.disconnect()
      removeEventListener('scroll', onscroll, true)
      removeEventListener('resize', place)
    }
  }
</script>

<div class="around" {@attach listen}>
  {#if found.length}
    <div class="menu suggestions" role="listbox" aria-label="Tasks" popover="manual" {@attach show}>
      {#each found as task, i (task.id)}
        <button type="button" role="option" id="{id}-{i}" tabindex="-1" aria-selected={i === active} class={{ active: i === active }} {@attach (element) => { if (i === active) element.scrollIntoView({ block: 'nearest' }) }}
          onmousedown={(event) => { event.preventDefault(); accept(task) }}>
          <span class="truncate grow">{nameOf(task)}</span>{#if task.project_id !== projectId}<span class="small muted truncate">{project(task.project_id)?.name}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .around { display: contents; }
  .suggestions { position: fixed; inset: auto; margin: 0; width: max-content; max-width: min(380px, calc(100vw - 16px)); overflow: auto; overscroll-behavior: contain; color: var(--text); background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; box-shadow: var(--shadow); font-size: 14px; }
  .suggestions button { gap: 12px; }
</style>
