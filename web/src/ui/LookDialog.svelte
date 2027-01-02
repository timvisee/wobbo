<script lang="ts">
  // Choose how a project looks. The page behind shows it too, until this closes.
  import { onDestroy, untrack } from 'svelte'
  import { newId } from '../lib/actions'
  import { EMOJI, SOME_HEADERS, isDrawing, mergeLook, tintOf, titleOf, type Look } from '../lib/looks'
  import { imageOf, loadImage, lookOf, preview, setLook, sharedLook, showImage, shrink } from '../lib/looks.svelte'
  import { membersOf, store } from '../lib/store.svelte'
  import { COLORS, color } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'
  import EmojiPicker from './EmojiPicker.svelte'
  import HeaderPicker from './HeaderPicker.svelte'
  import HeaderArt from './HeaderArt.svelte'
  import Icon from './Icon.svelte'
  import LookHeader from './LookHeader.svelte'
  import Modal from './Modal.svelte'
  import Popover from './Popover.svelte'

  let { project, onclose }: { project: Project; onclose: () => void } = $props()

  const filled = (look?: Look | null): Look => ({ tint: null, header: null, image: null, position: 50, emoji: null, ...$state.snapshot(look) })
  let look = $state<Look>(untrack(() => filled(project.look)))
  /** As it was when this opened, for who sees it. */
  const opened = untrack(() => $state.snapshot({ me: project.look ?? null, all: sharedLook(project) ?? null })) as { me: Look | null; all: Look | null }
  /** New pictures, by their ID. */
  const added: Record<string, string> = {}
  let problem = $state('')
  let busy = $state(false)

  $effect.pre(() => {
    preview.project = project.id
    preview.look = $state.snapshot(look)
  })
  onDestroy(() => (preview.project = undefined))
  for (const image of untrack(() => [project.look?.image, sharedLook(project)?.image])) if (image) void loadImage(untrack(() => project.id), image)

  const together = $derived(!project.is_inbox && membersOf(project.id).length > 1)
  /** Whether they can change it for everyone. */
  const allowed = $derived(project.owner_id === store.user?.id || !!project.members_edit)
  let onlyMe = $state(untrack(() => together && (!allowed || !!project.own_look)))
  const same = (a: Look | null, b: Look | null) => JSON.stringify(a) === JSON.stringify(b)
  const different = $derived(onlyMe && !same(result(look), result(filled(sharedLook(project)))))

  function choose(me: boolean) {
    // What they changed already is for whom they choose now.
    const untouched = same(result(look), result(filled(onlyMe ? opened.me : opened.all)))
    onlyMe = me
    if (untouched) look = filled(me ? opened.me : opened.all)
  }

  const shade = $derived(color(look.tint ?? project.color))
  /** One that isn't in the short list. */
  const other = $derived(look.emoji && !EMOJI.includes(look.emoji) ? look.emoji : undefined)
  /** A few, with the one that is chosen. */
  const headers = $derived((!isDrawing(look.header) || SOME_HEADERS.includes(look.header) ? SOME_HEADERS : [look.header, ...SOME_HEADERS]).slice(0, look.image ? 6 : 7))
  let browsing = $state(false)
  const plain = $derived(!look.tint && !look.header && !look.emoji)

  async function pick(event: Event & { currentTarget: HTMLInputElement }) {
    const input = event.currentTarget
    const file = input.files?.[0]
    if (!file) return
    problem = ''
    busy = true
    try {
      const picture = await shrink(file)
      const id = newId()
      added[id] = picture
      showImage(id, picture)
      Object.assign(look, { header: 'image', image: id, position: 50 })
    } catch (error) {
      problem = (error as Error).message
    } finally {
      busy = false
      input.value = ''
    }
  }

  /** Without what doesn't matter. */
  function result({ tint, header, image, position, emoji }: Look): Look | null {
    const picture = header === 'image' ? image : null
    return tint || header || emoji ? { tint, header, image: picture, position: picture ? position : 0, emoji } : null
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    const current = onlyMe ? project.look : sharedLook(project)
    // Others can change it too in the meantime.
    const next = result(mergeLook(filled(onlyMe ? opened.me : opened.all), $state.snapshot(look) as Look, filled(current)))
    if (!same(next, result(filled(current))) || (!onlyMe && project.own_look)) void setLook(project, next, onlyMe, next?.image ? added[next.image] : undefined)
    onclose()
  }
</script>

<Modal title="Look of {project.name}" look={lookOf(project)} {onclose} width={480}>
  <form onsubmit={submit}>
    <div class="preview" aria-hidden="true" {...tintOf(look)}>
      <div class="band"><LookHeader {look} color={shade} picture={imageOf(look)} /></div>
      <div class="sample">
        <strong>{#if look.emoji}{look.emoji}{' '}{/if}{project.name}</strong>
        <span><i></i>Something to do</span><span><i></i>Something else <em>Tomorrow</em></span>
      </div>
    </div>

    <fieldset>
      <legend>Header</legend>
      <div class="headers">
        <label class="none"><input type="radio" name="header" class="visually-hidden" value={null} bind:group={look.header} /><span class="tile">None</span></label>
        {#each headers as name (name)}
          {const title = $derived(titleOf(name))}
          <label {title}><input type="radio" name="header" class="visually-hidden" value={name} bind:group={look.header} aria-label={title} /><span class="tile"><HeaderArt {name} color={shade} /></span></label>
        {/each}
        {#if look.image}
          <label title="Your picture"><input type="radio" name="header" class="visually-hidden" value="image" bind:group={look.header} aria-label="Your picture" /><span class="tile"><img src={imageOf(look)} alt="" /></span></label>
        {/if}
        {#if !store.user?.demo_until}<label class="upload"><input type="file" accept="image/*" class="visually-hidden" onchange={pick} disabled={busy} aria-label="Choose a picture" /><span class="tile"><Icon name="plus" size={16} />{busy ? 'One moment' : look.image ? 'Another' : 'Picture'}</span></label>{/if}
        <button type="button" class="tile more" aria-haspopup="dialog" aria-label="More headers" onclick={() => (browsing = true)}><Icon name="plus" size={16} />More</button>
      </div>
      {#if look.header === 'image'}
        <label class="part small">Which part to show<input type="range" min="0" max="100" bind:value={look.position} /></label>
      {/if}
      {#if problem}<p class="problem small" role="alert">{problem}</p>{/if}
    </fieldset>

    <fieldset>
      <legend>Background</legend>
      <div class="colors">
        <input type="radio" name="tint" class="plain" value={null} bind:group={look.tint} aria-label="Plain" title="Plain" />
        {#each Object.entries(COLORS) as [name, value] (name)}
          <input type="radio" name="tint" value={name} bind:group={look.tint} aria-label={name} title={name} style:--color={value} />
        {/each}
      </div>
    </fieldset>

    <fieldset>
      <legend>Emoji</legend>
      <div class="emoji">
        <button type="button" aria-pressed={!look.emoji} aria-label="No emoji" title="No emoji" onclick={() => (look.emoji = null)}><span class="dot" style:background={color(project.color)}></span></button>
        {#each EMOJI as emoji (emoji)}<button type="button" aria-pressed={look.emoji === emoji} onclick={() => (look.emoji = emoji)}>{emoji}</button>{/each}
        {#if other}<button type="button" aria-pressed="true">{other}</button>{/if}
        <Popover class="more" label="All emoji">
          {#snippet button()}<Icon name="plus" size={17} />{/snippet}
          {#snippet children(close)}<EmojiPicker value={look.emoji} onpick={(emoji) => { look.emoji = emoji; close() }} />{/snippet}
        </Popover>
      </div>
    </fieldset>

    {#if together}
      {#if allowed}
        <fieldset class="who">
          <legend>Show this to</legend>
          <label><input type="radio" name="who" checked={!onlyMe} onchange={() => choose(false)} />Everyone</label>
          <label><input type="radio" name="who" checked={onlyMe} onchange={() => choose(true)} />Only me</label>
        </fieldset>
      {/if}
      <p class="muted small">
        {#if onlyMe}Only you see this look.{#if different}{' '}<button type="button" class="link" onclick={() => (look = filled(sharedLook(project)))}>Use the same as others</button>{/if}
        {:else}Everyone in this project sees this, except those who chose their own.{/if}
      </p>
    {/if}
    <div class="row">
      <button class="btn primary" disabled={busy}>Save</button>
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      {#if !plain}<button type="button" class="link small reset" onclick={() => { Object.assign(look, { tint: null, header: null, emoji: null }) }}>Back to plain</button>{/if}
    </div>
  </form>
  {#if browsing}<HeaderPicker value={look.header} color={shade} {look} onpick={(name) => (look.header = name)} onclose={() => (browsing = false)} />{/if}
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 8px 18px 18px; }
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  legend { padding: 0 0 6px; font-weight: 600; font-size: 14px; }
  .who { display: flex; flex-wrap: wrap; gap: 6px 18px; }
  .who label { display: flex; align-items: center; gap: 8px; }
  .who + p { margin-top: -8px; }
  .preview { overflow: hidden; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); }
  .band { --header: 74px; }
  .sample { display: grid; gap: 7px; padding: 11px 14px 13px; font-size: 13px; }
  .sample strong { font-size: 17px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sample span { display: flex; align-items: center; gap: 8px; }
  .sample i { width: 14px; height: 14px; border: 1.500px solid var(--p4); border-radius: 50%; }
  .sample em { font-style: normal; color: var(--muted); }
  .headers { display: grid; grid-template-columns: repeat(5, 1fr); gap: 8px; }
  .headers label { position: relative; cursor: pointer; }
  .tile { display: flex; align-items: center; justify-content: center; gap: 4px; height: 44px; overflow: hidden; border-radius: 8px; font-size: 13px; color: var(--muted); }
  .none .tile { border: 1px solid var(--line); }
  .upload .tile, .more.tile { border: 1px dashed var(--line); }
  .upload:hover .tile, .more.tile:hover { background: var(--bg-hover); color: var(--text); }
  .tile img { width: 100%; height: 100%; object-fit: cover; }
  :checked + .tile { outline: 2px solid var(--accent); outline-offset: 2px; }
  :focus-visible + .tile { outline: 2px solid var(--text); outline-offset: 2px; }
  .part { display: flex; align-items: center; gap: 12px; margin-top: 10px; color: var(--muted); }
  .part input { flex: 1; min-width: 0; }
  .problem { margin-top: 8px; color: var(--danger); }
  .colors { display: flex; flex-wrap: wrap; gap: 8px 13px; }
  .colors input { appearance: none; width: 24px; height: 24px; margin: 0; border: 0; border-radius: 50%; background: var(--color); cursor: pointer; }
  @media (hover: none) { .colors { display: grid; grid-template-columns: repeat(6, 36px); justify-content: space-between; gap: 12px; } .colors input { width: 36px; height: 36px; } }
  .colors .plain { --color: var(--muted); background: light-dark(#fff, #1d2123); border: 1px solid var(--p4); }
  .colors input:checked { outline: 2px solid var(--color); outline-offset: 2px; }
  .colors input:focus-visible { outline: 3px solid var(--text); outline-offset: 3px; }
  .emoji { display: flex; flex-wrap: wrap; gap: 3px; }
  .emoji > button { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 8px; font-size: 19px; line-height: 1; }
  .emoji > button:hover { background: var(--bg-hover); }
  .emoji > [aria-pressed='true'] { background: var(--accent-soft); outline: 2px solid var(--accent); outline-offset: -2px; }
  .emoji > :global(.more) { display: grid; place-items: center; width: 34px; height: 34px; border: 1px solid var(--line); border-radius: 8px; color: var(--muted); }
  .emoji > :global(.more:hover) { background: var(--bg-hover); }
  .reset { margin-left: auto; }
  @media (max-width: 420px) { .headers { grid-template-columns: repeat(4, 1fr); } }
</style>
