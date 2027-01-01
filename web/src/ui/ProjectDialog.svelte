<script lang="ts">
  import { untrack } from 'svelte'
  import { go } from '../lib/router.svelte'
  import { addProject, updateProject } from '../lib/actions'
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

  function submit(event: SubmitEvent) {
    event.preventDefault()
    input.name = input.name.trim()
    if (!input.name) return
    if (project) updateProject(project, { ...input })
    const id = project ? undefined : addProject({ ...input })
    onclose()
    if (id) go(`/project/${id}`)
  }
</script>

<Modal title={project ? 'Edit project' : 'New project'} look={project && lookOf(project)} {onclose} width={430}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={input.name} /></label>
    <ColorPicker bind:value={input.color} />
    <div class="layout"><span>Layout</span><LayoutPicker value={input.layout} onpick={(layout) => (input.layout = layout)} /></div>
    <button class="btn primary">{project ? 'Save' : 'Create project'}</button>
    {#if !project && uses('templates')}<button type="button" class="link small from" onclick={() => { onclose(); templateDialog.open = { use: true } }}>Use a template…</button>{/if}
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  .layout { display: grid; gap: 6px; }
  .from { justify-self: center; }
  .layout > span { font-weight: 600; font-size: 14px; }
</style>
