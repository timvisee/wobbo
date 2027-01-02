<script lang="ts">
  import { untrack } from 'svelte'
  import { go } from '../lib/router.svelte'
  import { addProject, updateProject } from '../lib/actions'
  import { membersOf, store } from '../lib/store.svelte'
  import { uses } from '../lib/settings.svelte'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { lookOf } from '../lib/looks.svelte'
  import { COLORS } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'
  import ColorPicker from './ColorPicker.svelte'
  import LayoutPicker from './LayoutPicker.svelte'
  import Modal from './Modal.svelte'

  let { project, onclose }: { project?: Project; onclose: () => void } = $props()

  let input = $state(
    untrack(() => ({
      name: project?.name ?? '',
      color: project?.color ?? Object.keys(COLORS)[1 + Math.floor(Math.random() * 9)],
      layout: project?.layout ?? 'list',
    })),
  )

  const shared = $derived(project && { name: project.shared_name ?? project.name, color: project.shared_color ?? project.color })
  /** As it was when this opened. Only what someone changes is sent, as others can change it meanwhile. */
  const opened = untrack(() => project && { layout: project.layout, members_edit: !!project.members_edit, me: { name: project.name, color: project.color }, all: { ...shared! } })
  const owner = $derived(!project || project.owner_id === store.user?.id)
  const together = $derived(!!project && !project.is_inbox && membersOf(project.id).length > 1)
  /** Whether they can change it for everyone. */
  const allowed = $derived(owner || !!project?.members_edit)
  let onlyMe = $state(untrack(() => together && (!allowed || !!project?.own_name || !!project?.own_color)))
  let others = $state(untrack(() => !!project?.members_edit))
  const different = $derived(!!shared && (input.name.trim() !== shared.name || input.color !== shared.color))

  function choose(me: boolean) {
    // What they changed already is for whom they choose now.
    const now = onlyMe ? opened!.me : opened!.all
    const untouched = input.name === now.name && input.color === now.color
    onlyMe = me
    if (untouched) Object.assign(input, me ? opened!.me : opened!.all)
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    input.name = input.name.trim()
    if (!input.name) return
    if (project) {
      const { name, color, layout } = input
      const before = onlyMe ? opened!.me : opened!.all
      const named = name !== before.name
      const colored = color !== before.color
      const changes: Partial<Project> = {
        ...(layout !== opened!.layout && { layout }),
        ...(named && (onlyMe ? { own_name: name === shared!.name ? null : name } : { name })),
        ...(colored && (onlyMe ? { own_color: color === shared!.color ? null : color } : { color })),
        // Or they wouldn't see what they just changed.
        ...(!onlyMe && (project.own_name || project.own_color) && { own_name: null, own_color: null }),
        ...(owner && together && others !== opened!.members_edit && { members_edit: others }),
      }
      if (Object.keys(changes).length) updateProject(project, changes)
    }
    const id = project ? undefined : addProject({ ...input })
    onclose()
    if (id) go(`/project/${id}`)
  }
</script>

<Modal title={project ? 'Edit project' : 'New project'} look={project && lookOf(project)} {onclose} width={430}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={input.name} /></label>
    <ColorPicker bind:value={input.color} />
    {#if together}
      {#if allowed}
        <fieldset>
          <legend>Name and color</legend>
          <label class="option"><input type="radio" name="who" checked={!onlyMe} onchange={() => choose(false)} /><span>For everyone</span></label>
          <label class="option"><input type="radio" name="who" checked={onlyMe} onchange={() => choose(true)} /><span>Only for me</span></label>
        </fieldset>
      {/if}
      {#if onlyMe}
        <p class="small muted">
          Only you see this name and color.
          {#if different}Others see “{shared!.name}”. <button type="button" class="link" onclick={() => Object.assign(input, shared)}>Use the same</button>{/if}
        </p>
      {/if}
      {#if owner}
        <label class="option"><input type="checkbox" bind:checked={others} /><span>Others can change the name, color and look</span></label>
      {/if}
    {/if}
    <div class="layout"><span>Layout</span><LayoutPicker value={input.layout} onpick={(layout) => (input.layout = layout)} /></div>
    <button class="btn primary">{project ? 'Save' : 'Create project'}</button>
    {#if !project && uses('templates')}<button type="button" class="link small from" onclick={() => { onclose(); templateDialog.open = { use: true } }}>Use a template…</button>{/if}
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  .layout { display: grid; gap: 6px; }
  fieldset { display: flex; flex-wrap: wrap; gap: 6px 18px; border: 0; margin: 0; padding: 0; }
  legend { font-weight: 600; font-size: 14px; padding: 0 0 6px; }
  .option { display: flex; align-items: center; gap: 8px; }
  p { margin: -6px 0 0; }
  .from { justify-self: center; }
  .layout > span { font-weight: 600; font-size: 14px; }
</style>
