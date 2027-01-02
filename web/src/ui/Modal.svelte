<script lang="ts" module>
  /** Open dialogs, the last one is on top. */
  export const dialogs = $state<symbol[]>([])
  /** What had the focus on the page, before the first dialog opened. */
  let onPage: HTMLElement | undefined
</script>

<script lang="ts">
  import { allowClicks, ignoreRepeat, pullsDown } from '../lib/touch'
  import { tick, untrack, type Snippet } from 'svelte'
  import { isLost, toContent } from '../lib/focus'
  import { tintOf, type Look } from '../lib/looks'
  import Icon from './Icon.svelte'
  import Toasts from './Toasts.svelte'

  interface Props {
    /** Afterwards, with `showModal` of its target to open it again. */
    onclose: (event: Event) => void
    title: string
    width?: number
    /** Leave out the header. The title is still read to screen readers. */
    bare?: boolean
    /** Fill the screen on phones. */
    full?: boolean
    /** Of the project that this is about, to have the same tint. */
    look?: Look | null
    children: Snippet
  }
  let { onclose, title, width = 460, bare = false, full = false, look, children }: Props = $props()

  const tint = $derived(tintOf(look))

  let dialog: HTMLDialogElement
  let pressedOutside = false
  /** Where something in it was clicked last. */
  let clicked: MouseEvent | undefined
  const id = Symbol()

  /** Continue where the keyboard was. Browsers only do this for a dialog that closes itself. */
  function giveBack(from: HTMLElement | undefined) {
    // Something else took the focus already, such as the next dialog.
    if (!isLost()) return
    const task = onPage?.closest<HTMLElement>('main [data-task]')?.dataset.task
    const target = [from, onPage].find((element) => element?.isConnected)
      // It may have moved to another list.
      ?? (task && document.querySelector<HTMLElement>(`main [data-task="${CSS.escape(task)}"] [data-open]`))
    if (target) target.focus({ preventScroll: true })
    // The start of the page can't take it back by itself.
    if (!isLost()) return
    if (dialogs.length) [...document.querySelectorAll<HTMLElement>('dialog[open]')].at(-1)?.focus()
    else toContent()
  }

  const show = (element: HTMLDialogElement) => {
    const active = document.activeElement
    const from = active instanceof HTMLElement && active !== document.body ? active : undefined
    if (from && !from.closest('dialog')) onPage = from
    element.showModal()
    allowClicks()
    pullsDown(element)
    // Or the dialog itself, instead of the first button that happens to be in it.
    ;(element.querySelector<HTMLElement>('[data-autofocus]') ?? element).focus()
    // Untracked, as this would otherwise run again for every other dialog.
    untrack(() => dialogs.push(id))
    return () => {
      ignoreRepeat(clicked)
      dialogs.splice(dialogs.indexOf(id), 1)
      tick().then(() => {
        giveBack(from)
        // Not for a dialog that is opened later on, from somewhere else.
        if (!dialogs.length) onPage = undefined
      })
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-label={title}
  tabindex="-1"
  class={{ full, bare }}
  data-tint={tint['data-tint']}
  style="--width: {width}px; {tint.style ?? ''}"
  {onclose}
  onmousedown={(event) => (pressedOutside = event.target === dialog && !document.querySelector('[popover=auto]:popover-open'))}
  onclick={(event) => event.target === dialog && pressedOutside && dialog.close()}
  onclickcapture={(event) => (clicked = event)}
  onkeydowncapture={() => (clicked = undefined)}
  {@attach show}
>
  <div class="grip"></div>
  <div class="content">
    {#if !bare}
      <header>
        <h2>{title}</h2>
        <button type="button" class="icon-btn" aria-label="Close" onclick={() => dialog.close()}><Icon name="close" /></button>
      </header>
    {/if}
    {@render children()}
  </div>
  <!-- Everything outside of an open dialog can't be clicked. -->
  {#if dialogs.at(-1) === id}<Toasts />{/if}
</dialog>

<style>
  dialog {
    --fits: min(var(--width), 100vw - 16px);
    width: var(--fits);
    max-width: none;
    /* Leaves room for the margin, or the end could not be reached. */
    max-height: calc(90dvh - 16px);
    /* In the middle of the page next to the sidebar, as far as there is room. */
    margin: 10dvh auto auto clamp(8px, (100vw + var(--sidebar, 0px) - var(--fits)) / 2, 100vw - var(--fits) - 8px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg-dialog);
    color: var(--text);
    box-shadow: var(--shadow);
    outline: none;
    animation: appear 0.14s ease-out;
  }
  dialog::backdrop { background: var(--backdrop); animation: fade 0.14s; }
  @keyframes appear { from { opacity: 0; transform: translateY(-10px); } }
  @keyframes fade { from { opacity: 0; } }
  header { position: sticky; top: 0; z-index: 1; background: var(--bg-dialog); display: flex; align-items: center; justify-content: space-between; padding: 14px 12px 4px 18px; }
  h2 { min-width: 0; font-size: 17px; overflow-wrap: anywhere; }
  .grip { display: none; }
  @media (max-width: 760px) {
    /* From the bottom, within reach of a thumb. Pull it down to close it, see lib/touch.ts. */
    dialog:not(.full) {
      width: 100vw; max-width: 560px; max-height: calc(100dvh - 24px - env(safe-area-inset-top) - var(--keyboard, 0px)); margin: auto auto var(--keyboard, 0px);
      padding-bottom: env(safe-area-inset-bottom); border-width: 1px 0 0; border-radius: 18px 18px 0 0; animation-name: rise;
    }
    dialog { overscroll-behavior: contain; transition: translate 0.17s ease-out; }
    @keyframes rise { from { transform: translateY(60px); opacity: 0; } }
    .grip { display: block; position: sticky; top: 0; z-index: 2; height: 0; pointer-events: none; }
    .grip::before { content: ''; position: absolute; top: 6px; left: 50%; width: 36px; height: 4px; margin-left: -18px; border-radius: 2px; background: var(--line); }
    dialog:not(.full) .content { padding-top: 10px; }
    header { padding-top: 10px; }
    dialog.full { width: 100vw; height: calc(100dvh - var(--keyboard, 0px)); max-width: none; max-height: none; margin: 0; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); border: 0; border-radius: 0; }
  }
</style>
