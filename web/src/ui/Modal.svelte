<script lang="ts" module>
  /** Open dialogs, the last one is on top. */
  export const dialogs = $state<symbol[]>([])
  /** What had the focus on the page, before the first dialog opened. */
  let onPage: HTMLElement | undefined
</script>

<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import Toasts from './Toasts.svelte'

  interface Props {
    onclose: () => void
    title: string
    width?: number
    /** Leave out the header. The title is still read to screen readers. */
    bare?: boolean
    /** Fill the screen on phones. */
    full?: boolean
    children: Snippet
  }
  let { onclose, title, width = 460, bare = false, full = false, children }: Props = $props()

  let dialog: HTMLDialogElement
  let pressedOutside = false
  const id = Symbol()

  /** Continue where the keyboard was. Browsers only do this for a dialog that closes itself. */
  function giveBack(from: HTMLElement | undefined) {
    // Something else took the focus already, such as the next dialog.
    if (document.activeElement && document.activeElement !== document.body) return
    const task = onPage?.closest<HTMLElement>('main [data-task]')?.dataset.task
    const target = [from, onPage].find((element) => element?.isConnected)
      // It may have moved to another list.
      ?? (task && document.querySelector<HTMLElement>(`main [data-task="${CSS.escape(task)}"] [data-open]`))
    if (target) target.focus({ preventScroll: true })
  }

  const show = (element: HTMLDialogElement) => {
    const active = document.activeElement
    const from = active instanceof HTMLElement && active !== document.body ? active : undefined
    if (from && !from.closest('dialog')) onPage = from
    element.showModal()
    // Or the dialog itself, instead of the first button that happens to be in it.
    ;(element.querySelector<HTMLElement>('[data-autofocus]') ?? element).focus()
    // Untracked, as this would otherwise run again for every other dialog.
    untrack(() => dialogs.push(id))
    return () => {
      dialogs.splice(dialogs.indexOf(id), 1)
      tick().then(() => giveBack(from))
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-label={title}
  tabindex="-1"
  class={{ full }}
  style:width="{width}px"
  {onclose}
  onmousedown={(event) => (pressedOutside = event.target === dialog)}
  onclick={(event) => event.target === dialog && pressedOutside && dialog.close()}
  {@attach show}
>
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
    max-width: calc(100vw - 16px);
    /* Leaves room for the margin, or the end could not be reached. */
    max-height: calc(90dvh - 16px);
    margin: 10dvh auto auto;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text);
    box-shadow: var(--shadow);
    outline: none;
    animation: appear 0.14s ease-out;
  }
  dialog::backdrop { background: var(--backdrop); animation: fade 0.14s; }
  @keyframes appear { from { opacity: 0; transform: translateY(-10px); } }
  @keyframes fade { from { opacity: 0; } }
  header { position: sticky; top: 0; z-index: 1; background: var(--bg-raised); display: flex; align-items: center; justify-content: space-between; padding: 14px 12px 4px 18px; }
  h2 { font-size: 17px; }
  @media (max-width: 760px) {
    dialog { margin-top: 8px; max-height: calc(100dvh - 16px); }
    dialog.full { width: 100vw !important; height: 100dvh; max-width: none; max-height: none; margin: 0; border: 0; border-radius: 0; }
  }
</style>
