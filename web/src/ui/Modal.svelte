<script lang="ts" module>
  /** Open dialogs, the last one is on top. */
  export const dialogs = $state<symbol[]>([])
</script>

<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import Toasts from './Toasts.svelte'

  interface Props {
    onclose: () => void
    title: string
    width?: number
    /** Leave out the header. The title is still read to screen readers. */
    bare?: boolean
    children: Snippet
  }
  let { onclose, title, width = 460, bare = false, children }: Props = $props()

  let dialog: HTMLDialogElement
  let pressedOutside = false
  const id = Symbol()

  const show = (element: HTMLDialogElement) => {
    element.showModal()
    element.querySelector<HTMLElement>('[data-autofocus]')?.focus()
    // Untracked, as this would otherwise run again for every other dialog.
    untrack(() => dialogs.push(id))
    return () => void dialogs.splice(dialogs.indexOf(id), 1)
  }
</script>

<dialog
  bind:this={dialog}
  aria-label={title}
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
    max-height: calc(100dvh - 32px);
    margin: 10vh auto auto;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text);
    box-shadow: var(--shadow);
  }
  dialog::backdrop { background: rgb(10 20 16 / 0.45); }
  header { display: flex; align-items: center; justify-content: space-between; padding: 14px 12px 4px 18px; }
  h2 { font-size: 17px; }
  @media (max-width: 760px) {
    dialog { margin-top: 8px; max-height: calc(100dvh - 16px); }
  }
</style>
