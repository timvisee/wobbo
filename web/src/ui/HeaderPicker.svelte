<script lang="ts">
  // A dialog with all drawings for the top of a project, by what they are about.
  import { fold } from '../lib/fold'
  import { findHeaders, type Look } from '../lib/looks'
  import HeaderArt from './HeaderArt.svelte'
  import Modal from './Modal.svelte'

  let { value, color, look, onpick, onclose }: { value?: string | null; color: string; look?: Look; onpick: (name: string) => void; onclose: () => void } = $props()

  let text = $state('')
  const groups = $derived(Object.entries(Object.groupBy(findHeaders(fold(text)), ({ group }) => group)))

  /** Those that were in view. Each has a lot of shapes. */
  let seen = $state.raw(new Set<string>())
  const watch = (name: string) => (element: HTMLElement) => {
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return
      seen = new Set([...seen, name])
      observer.disconnect()
    }, { root: element.closest('.all'), rootMargin: '120px' })
    observer.observe(element)
    return () => observer.disconnect()
  }
</script>

<Modal title="Headers" {look} {onclose} width={760}>
  <input class="field" data-autofocus type="search" placeholder="Find a header, such as “garden”" aria-label="Find a header" autocomplete="off" bind:value={text}
    onkeydown={(event) => { if (event.key === 'Enter') event.preventDefault() }} />
  <div class="all">
    {#each groups as [group, headers] (group)}
      <section aria-label={group}>
        <h3 class="small muted">{group}</h3>
        <div class="grid">
          {#each headers as { name, title } (name)}
            <button type="button" aria-pressed={name === value} onclick={() => { onpick(name); onclose() }}>
              <span {@attach watch(name)}>{#if seen.has(name)}<HeaderArt {name} {color} />{/if}</span>{title}
            </button>
          {/each}
        </div>
      </section>
    {:else}<p class="small muted none">Nothing found. You can also use a picture of your own.</p>{/each}
  </div>
</Modal>

<style>
  .field { display: block; width: calc(100% - 32px); margin: 8px 16px 6px; }
  /* The same height while searching, so that the dialog doesn't jump. */
  .all { position: relative; height: min(560px, 62dvh); overflow-y: auto; overscroll-behavior: contain; padding: 0 14px 14px; }
  h3 { padding: 8px 2px 5px; font-weight: 600; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(200px, 44%), 1fr)); gap: 9px; }
  button { display: grid; gap: 3px; padding: 4px 4px 3px; border-radius: 10px; font-size: 13px; text-align: left; }
  button:hover { background: var(--bg-hover); }
  button span { display: block; height: 62px; overflow: hidden; border-radius: 7px; background: var(--bg-hover); }
  [aria-pressed='true'] { background: var(--accent-soft); font-weight: 600; outline: 2px solid var(--accent); outline-offset: -2px; }
  button:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
  .none { padding: 14px 4px; }
</style>
